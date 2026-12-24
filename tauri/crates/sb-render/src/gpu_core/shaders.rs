use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, OnceLock};

use parking_lot::Mutex;
use wgpu::naga;
use wgpu::naga::front::wgsl;
use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};

use super::preprocess::{preprocess, Preprocessed};
use super::{Gpu, ShaderFiles};

/// A shader and the names defined for one variant of it, such as `FlverShader` with `MATERIAL_BLEND` and `SELECTED`
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShaderKey {
    name: &'static str,
    defines: BTreeSet<&'static str>,
}

impl ShaderKey {
    /// `name` is the file's, without `.wgsl`
    pub fn new(name: &'static str) -> Self {
        Self { name, defines: BTreeSet::new() }
    }

    pub fn has(&self, define: &str) -> bool {
        self.defines.contains(define)
    }

    pub fn with(mut self, define: &'static str) -> Self {
        self.defines.insert(define);
        self
    }
}

impl fmt::Display for ShaderKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)?;
        self.defines.iter().try_for_each(|define| write!(f, " {define}"))
    }
}

/// What is wrong with a shader, with the file and line it is in
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("shader {shader}: {message}")]
pub struct ShaderError {
    pub shader: String,
    pub message: String,
}

pub struct Shader {
    pub module: wgpu::ShaderModule,
    /// The numbers of its `override`s
    pub(super) overrides: BTreeSet<u16>,
    /// Entry point and workgroup size of its compute shaders
    pub(super) workgroups: Vec<(String, [u32; 3])>,
}

type Compiled = Arc<OnceLock<Result<Arc<Shader>, ShaderError>>>;

/// All shaders of the renderer. Each variant is compiled when it is first asked for, and once.
pub struct Shaders {
    gpu: Arc<Gpu>,
    files: HashMap<&'static str, &'static str>,
    compiled: Mutex<HashMap<ShaderKey, Compiled>>,
}

impl Shaders {
    /// With the files of every package that has some. Two files can't have the same name.
    pub fn new(gpu: &Arc<Gpu>, packages: &[ShaderFiles]) -> Self {
        Self { gpu: gpu.clone(), files: collect(packages), compiled: Default::default() }
    }

    pub fn get(&self, key: &ShaderKey) -> Result<Arc<Shader>, ShaderError> {
        // The lock isn't held while compiling, so that threads can compile different shaders
        let entry = self.compiled.lock().entry(key.clone()).or_default().clone();
        entry.get_or_init(|| self.compile(key).map(Arc::new)).clone()
    }

    fn compile(&self, key: &ShaderKey) -> Result<Shader, ShaderError> {
        let (source, module) = parse(&self.files, key)?;
        let overrides = module.overrides.iter().filter_map(|(_, constant)| constant.id).collect();
        let compute = module.entry_points.iter().filter(|entry| entry.stage == naga::ShaderStage::Compute);
        let workgroups = compute.map(|entry| (entry.name.clone(), entry.workgroup_size)).collect();

        let scope = self.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let descriptor = wgpu::ShaderModuleDescriptor {
            label: Some(key.name),
            source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module.clone())),
        };
        let compiled = self.gpu.device.create_shader_module(descriptor);
        if let Some(error) = pollster::block_on(scope.pop()) {
            // wgpu has no source to point at, so say it again with ours where our check finds it too
            validate(key, &source, &module)?;
            // What is left is what this card can't do
            let message = self.explain(&source).unwrap_or_else(|| error.to_string());
            return Err(ShaderError { shader: key.to_string(), message });
        }
        Ok(Shader { module: compiled, overrides, workgroups })
    }

    /// Why the device refuses a shader, which it only says of one that it gets as text
    fn explain(&self, source: &Preprocessed) -> Option<String> {
        let scope = self.gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
        let text = source.text.as_str().into();
        let descriptor = wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(text) };
        let refused = self.gpu.device.create_shader_module(descriptor);
        drop(pollster::block_on(scope.pop()));
        let info = pollster::block_on(refused.get_compilation_info());
        let messages = info.messages.iter().map(|message| match message.location {
            Some(location) => format!("{}{}", message.message, point_at_line(source, location.line_number, "here")),
            None => message.message.clone(),
        });
        messages.reduce(|all, next| format!("{all}\n{next}"))
    }
}

/// Checks one variant of a shader without a graphics card, for tests that go over all of them
pub fn check_shader(packages: &[ShaderFiles], key: &ShaderKey) -> Result<(), ShaderError> {
    let (source, module) = parse(&collect(packages), key)?;
    validate(key, &source, &module)
}

fn collect(packages: &[ShaderFiles]) -> HashMap<&'static str, &'static str> {
    let mut files = HashMap::new();
    for (name, text) in packages.iter().flat_map(|package| package.iter()) {
        assert!(files.insert(*name, *text).is_none(), "two shader files are named {name}");
    }
    files
}

fn parse(
    files: &HashMap<&'static str, &'static str>,
    key: &ShaderKey,
) -> Result<(Preprocessed, naga::Module), ShaderError> {
    let error = |message| ShaderError { shader: key.to_string(), message };
    let source = preprocess(files, &format!("{}.wgsl", key.name), key.defines.iter().copied()).map_err(error)?;
    // Everything is allowed here. What this card can't do is found when the module is made
    let options = wgsl::Options { parse_doc_comments: false, capabilities: Capabilities::all() };
    match wgsl::Frontend::new_with_options(options).parse(&source.text) {
        Ok(module) => match module.entry_points.iter().find(|entry| entry.workgroup_size_overrides.is_some()) {
            Some(entry) => {
                Err(error(format!("the workgroup size of {} must be a constant, not an override", entry.name)))
            }
            None => Ok((source, module)),
        },
        Err(parse_error) => {
            let mut message = parse_error.message().to_owned();
            for (span, label) in parse_error.labels() {
                message.push_str(&point_at(&source, span, label));
            }
            parse_error.notes().for_each(|note| message.push_str(&format!("\n  {note}")));
            Err(error(message))
        }
    }
}

fn validate(key: &ShaderKey, source: &Preprocessed, module: &naga::Module) -> Result<(), ShaderError> {
    let checked = Validator::new(ValidationFlags::all(), Capabilities::all()).validate(module);
    let Err(error) = checked else { return Ok(()) };
    let mut message = error.as_inner().to_string();
    let mut cause = std::error::Error::source(error.as_inner());
    while let Some(inner) = cause {
        message.push_str(&format!(": {inner}"));
        cause = inner.source();
    }
    for (span, label) in error.spans() {
        message.push_str(&point_at(source, *span, label));
    }
    Err(ShaderError { shader: key.to_string(), message })
}

fn point_at(source: &Preprocessed, span: naga::Span, label: &str) -> String {
    if !span.is_defined() {
        return String::new();
    }
    point_at_line(source, span.location(&source.text).line_number, label)
}

fn point_at_line(source: &Preprocessed, line: u32, label: &str) -> String {
    // The end of the text, where something is missing, is one line after the last
    let number = (line as usize).min(source.text.lines().count());
    let Some((file, line)) = source.place(number) else { return String::new() };
    let text = source.text.lines().nth(number - 1).unwrap_or_default().trim();
    format!("\n  {file}:{line}: {label}\n    {text}")
}

/// The names of a struct's fields and where each begins, and the size of all
#[cfg(test)]
pub(crate) type StructLayout = (Vec<(String, u64)>, u64);

/// The structs of a shader, to compare with what is written for them
#[cfg(test)]
pub(crate) fn layouts_of(
    packages: &[ShaderFiles],
    key: &ShaderKey,
) -> Result<HashMap<String, StructLayout>, ShaderError> {
    let (_, module) = parse(&collect(packages), key)?;
    let layout = |(_, ty): (_, &naga::Type)| {
        let naga::TypeInner::Struct { members, span } = &ty.inner else { return None };
        let fields = members.iter().map(|member| (member.name.clone().unwrap_or_default(), member.offset.into()));
        Some((ty.name.clone()?, (fields.collect(), u64::from(*span))))
    };
    Ok(module.types.iter().filter_map(layout).collect())
}
