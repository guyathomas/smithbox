//! Server requests are synchronous editor operations. A cancelled RPC
//! may still be waiting for a lock but it must never publish a late edit.
use super::{internal::soapstone_server::Soapstone, *};
use sb_contract::{event::LoadState, Host, ProjectId};
use sb_core::app_host::Projects;
use std::sync::{Arc, Weak};
use tokio_util::sync::CancellationToken;
use tonic::{Request, Response, Status};

type Reply<T> = Result<Response<T>, Status>;

pub(super) struct Service {
    host: Weak<Host>,
    stopped: CancellationToken,
}

struct Call {
    host: Arc<Host>,
    project: Option<ProjectId>,
    token: CancellationToken,
}

fn selected(host: &Host) -> Option<ProjectId> {
    let projects = host.shared.get::<Projects>();
    let active = projects.open_project(projects.selected?).ok()?;
    (active.state == LoadState::Loaded).then_some(active.id)
}

impl Call {
    fn check(&self) -> Result<(), Status> {
        if self.token.is_cancelled() || !server::allowed(&self.host.shared) {
            return Err(Status::cancelled("The request was cancelled."));
        }
        if selected(&self.host) != self.project {
            return Err(Status::aborted("The selected project changed."));
        }
        Ok(())
    }
    fn read<T>(&self, f: impl FnOnce(Option<&Project>) -> T) -> Result<T, Status> {
        self.check()?;
        match self.project {
            None => Ok(f(None)),
            Some(id) => self
                .host
                .read_project(id, |p| Ok(self.check().map(|()| f(Some(p)))))
                .map_err(|_| Status::aborted("The selected project is no longer open."))?,
        }
    }
    // Only the preferred language has to be present at project open. Read
    // requested languages before locking the project for the actual RPC.
    fn prepare(&self, resource: Option<&EditorResource>) -> Result<(), Status> {
        let Some(resource) = resource.filter(|r| r.r#type() == EditorResourceType::Fmg) else { return Ok(()) };
        let files = self.read(|p| p.map(|p| objects::fmg::unread(p, resource)).unwrap_or_default())?;
        let cx = sb_contract::TaskContext::detached(&self.host, self.project);
        for chunk in files.chunks(16) {
            self.check()?;
            ed_text::text_core::read_containers(&cx, chunk)
                .map_err(|_| Status::aborted("The requested texts could not be loaded."))?;
        }
        Ok(())
    }
    fn edit<T>(&self, f: impl FnOnce(Option<&mut Project>) -> T) -> Result<T, Status> {
        self.check()?;
        match self.project {
            None => Ok(f(None)),
            Some(id) => self
                .host
                .edit_project(id, |p| Ok(self.check().map(|()| f(Some(p)))))
                .map_err(|_| Status::aborted("The selected project is no longer open."))?,
        }
    }
}

impl Service {
    pub(super) fn new(host: Weak<Host>, stopped: CancellationToken) -> Self {
        Self { host, stopped }
    }

    async fn run<A: Send + 'static, B: Send + 'static>(
        &self,
        request: Request<A>,
        work: impl FnOnce(Call, A) -> Result<B, Status> + Send + 'static,
    ) -> Reply<B> {
        if request.metadata().contains_key("origin") {
            return Err(Status::permission_denied("Browser requests are not accepted."));
        }
        let host = self.host.upgrade().ok_or_else(|| Status::unavailable("The editor is closing."))?;
        let token = self.stopped.child_token();
        let _cancel = token.clone().drop_guard();
        let call = Call { project: selected(&host), host, token };
        let request = request.into_inner();
        let result = tokio::task::spawn_blocking(move || work(call, request))
            .await
            .map_err(|_| Status::internal("The editor could not complete the request."))??;
        Ok(Response::new(result))
    }
}

#[tonic::async_trait]
impl Soapstone for Service {
    async fn get_server_info(&self, request: Request<ServerInfoRequest>) -> Reply<ServerInfoResponse> {
        self.run(request, |call, _| {
            let version = call.host.shared.get::<sb_core::app_host::Version>().0.clone();
            call.read(|p| objects::info(p, version))
        })
        .await
    }

    async fn search_objects(&self, request: Request<SearchObjectsRequest>) -> Reply<SearchObjectsResponse> {
        self.run(request, |call, request| {
            let query = objects::Search::new(request)?;
            call.prepare(query.resource.as_ref())?;
            call.read(|p| query.run(p, &call.token))?
        })
        .await
    }

    async fn get_object(&self, request: Request<GetObjectRequest>) -> Reply<GetObjectResponse> {
        self.run(request, |call, r| {
            call.prepare(r.resource.as_ref())?;
            call.read(|p| {
                let keys = r.key.into_iter().collect();
                objects::batch(p, r.resource, keys, &r.properties, &call.token)
                    .map(|results| GetObjectResponse { result: results.into_iter().next() })
            })?
        })
        .await
    }

    async fn batch_get_objects(&self, request: Request<BatchGetObjectsRequest>) -> Reply<BatchGetObjectsResponse> {
        self.run(request, |call, r| {
            call.prepare(r.resource.as_ref())?;
            let results = call.read(|p| objects::batch(p, r.resource, r.keys, &r.properties, &call.token))??;
            Ok(BatchGetObjectsResponse { results })
        })
        .await
    }

    async fn open_resource(&self, request: Request<OpenResourceRequest>) -> Reply<OpenResourceResponse> {
        self.run(request, |call, r| {
            call.edit(|p| {
                if let Some(p) = p {
                    objects::open_resource(p, r);
                }
                OpenResourceResponse {}
            })
        })
        .await
    }

    async fn open_object(&self, request: Request<OpenObjectRequest>) -> Reply<OpenObjectResponse> {
        self.run(request, |call, r| {
            call.prepare(r.resource.as_ref())?;
            call.edit(|p| {
                if let Some(p) = p {
                    objects::open_object(p, r);
                }
                OpenObjectResponse {}
            })
        })
        .await
    }

    async fn open_search(&self, request: Request<OpenSearchRequest>) -> Reply<OpenSearchResponse> {
        self.run(request, |call, r| {
            call.edit(|p| {
                if let Some(p) = p {
                    objects::open_search(p, r);
                }
                OpenSearchResponse {}
            })
        })
        .await
    }

    async fn execute_mass_edit(&self, request: Request<ExecuteMassEditRequest>) -> Reply<ExecuteMassEditResponse> {
        self.run(request, |call, r| call.edit(|p| params::mass_edit(p, r, || call.check().is_ok()))).await
    }
    async fn set_param_cell(&self, request: Request<SetParamCellRequest>) -> Reply<SetParamCellResponse> {
        self.run(request, |call, r| call.edit(|p| params::set(p, r))).await
    }
    async fn reload_params(&self, request: Request<ReloadParamsRequest>) -> Reply<ReloadParamsResponse> {
        self.run(request, |call, r| call.read(|p| params::reload(p, r))).await
    }
    async fn list_params(&self, request: Request<ListParamsRequest>) -> Reply<ListParamsResponse> {
        self.run(request, |call, _| call.read(params::list)).await
    }
    async fn describe_param(&self, request: Request<DescribeParamRequest>) -> Reply<DescribeParamResponse> {
        self.run(request, |call, r| call.read(|p| params::describe(p, r))).await
    }
    async fn get_param_row(&self, request: Request<GetParamRowRequest>) -> Reply<GetParamRowResponse> {
        self.run(request, |call, r| call.read(|p| params::one(p, r))).await
    }
    async fn get_param_rows(&self, request: Request<GetParamRowsRequest>) -> Reply<GetParamRowsResponse> {
        self.run(request, |call, r| call.read(|p| params::rows(p, r))).await
    }
    async fn list_param_rows(&self, request: Request<ListParamRowsRequest>) -> Reply<ListParamRowsResponse> {
        self.run(request, |call, r| call.read(|p| params::summary(p, r))).await
    }
}
