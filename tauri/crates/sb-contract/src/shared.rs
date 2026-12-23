use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock};

use parking_lot::{ReentrantMutex, RwLock};

use crate::editor::Editor;
use crate::list::ListSource;
use crate::props::{Decorator, PropertyProvider};
use crate::task::Tasks;
use crate::{AppError, Result};

type Anything = Box<dyn Any + Send + Sync>;

/// What every thread may read without holding a lock: settings, localization and the like, services, and what the
/// editors registered. Clones are the same object.
#[derive(Clone, Default)]
pub struct Shared(Arc<Inner>);

#[derive(Default)]
struct Inner {
    values: RwLock<HashMap<TypeId, Anything>>,
    updating: ReentrantMutex<()>,
    services: RwLock<Services>,
    registered: OnceLock<Registered>,
    tasks: Arc<Tasks>,
}

/// What the editors registered beside their commands.
#[derive(Default)]
pub struct Registered {
    pub(crate) editors: Vec<Arc<dyn Editor>>,
    pub(crate) providers: BTreeMap<&'static str, Arc<dyn PropertyProvider>>,
    pub(crate) decorators: BTreeMap<&'static str, Vec<Arc<dyn Decorator>>>,
    pub(crate) lists: BTreeMap<&'static str, Arc<dyn ListSource>>,
}

#[derive(Default)]
pub(crate) struct Services(HashMap<TypeId, Vec<Anything>>);

impl Services {
    pub(crate) fn add<S: ?Sized + Any + Send + Sync>(&mut self, service: Arc<S>) {
        self.0.entry(TypeId::of::<S>()).or_default().push(Box::new(service));
    }

    fn all<S: ?Sized + Any + Send + Sync>(&self) -> impl DoubleEndedIterator<Item = Arc<S>> + '_ {
        self.0.get(&TypeId::of::<S>()).into_iter().flatten().filter_map(|s| s.downcast_ref::<Arc<S>>().cloned())
    }
}

impl Shared {
    /// The value as it is now. Take it once at the start of a command and use it to the end.
    pub fn get<T: Any + Send + Sync + Default>(&self) -> Arc<T> {
        if let Some(value) = self.stored() {
            return value;
        }
        let _updating = self.0.updating.lock();
        self.stored().unwrap_or_else(|| self.store(Arc::new(T::default())))
    }

    /// Changes a copy and puts it in place of the value. Those who hold the old one keep it.
    pub fn update<T: Any + Send + Sync + Default + Clone, R>(&self, change: impl FnOnce(&mut T) -> R) -> R {
        let _updating = self.0.updating.lock();
        let mut value = T::clone(&self.get::<T>());
        let result = change(&mut value);
        self.store(Arc::new(value));
        result
    }

    fn stored<T: Any + Send + Sync>(&self) -> Option<Arc<T>> {
        self.0.values.read().get(&TypeId::of::<T>())?.downcast_ref::<Arc<T>>().cloned()
    }

    fn store<T: Any + Send + Sync>(&self, value: Arc<T>) -> Arc<T> {
        self.0.values.write().insert(TypeId::of::<T>(), Box::new(value.clone()));
        value
    }

    /// Adds a service. The host does this for what [`Registry::service`](crate::Registry::service) got.
    pub fn provide<S: ?Sized + Any + Send + Sync>(&self, service: Arc<S>) {
        self.0.services.write().add(service);
    }

    /// The service, or `None` when the crate that has it isn't part of the program: the feature hides itself then.
    /// If there are several, the one added last.
    pub fn service<S: ?Sized + Any + Send + Sync>(&self) -> Option<Arc<S>> {
        self.0.services.read().all().next_back()
    }

    /// For services of which each editor has its own, such as `UsedBy`.
    pub fn services<S: ?Sized + Any + Send + Sync>(&self) -> Vec<Arc<S>> {
        self.0.services.read().all().collect()
    }

    pub fn tasks(&self) -> &Arc<Tasks> {
        &self.0.tasks
    }

    /// In the order they were registered.
    pub fn editors(&self) -> &[Arc<dyn Editor>] {
        self.0.registered.get().map_or(&[], |r| &r.editors)
    }

    pub fn editor(&self, id: &str) -> Option<&Arc<dyn Editor>> {
        self.editors().iter().find(|e| e.id() == id)
    }

    pub fn provider(&self, source: &str) -> Result<&Arc<dyn PropertyProvider>> {
        self.0
            .registered
            .get()
            .and_then(|r| r.providers.get(source))
            .ok_or_else(|| AppError::not_found(format!("There is no property provider \"{source}\"")))
    }

    pub fn decorators(&self, source: &str) -> &[Arc<dyn Decorator>] {
        self.0.registered.get().and_then(|r| r.decorators.get(source)).map_or(&[], |d| d)
    }

    pub fn list_source(&self, source: &str) -> Result<&Arc<dyn ListSource>> {
        self.0
            .registered
            .get()
            .and_then(|r| r.lists.get(source))
            .ok_or_else(|| AppError::not_found(format!("There is no list \"{source}\"")))
    }

    pub(crate) fn set_registered(&self, registered: Registered, services: Services) {
        assert!(self.0.registered.set(registered).is_ok(), "a Shared belongs to one Host");
        let mut all = self.0.services.write();
        // In front of those already there, as the last one counts: what main or a test provided itself wins
        for (kind, added) in services.0 {
            all.0.entry(kind).or_default().splice(0..0, added);
        }
    }
}
