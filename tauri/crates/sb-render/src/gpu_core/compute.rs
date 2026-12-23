use super::{Constants, PipelineError, Pipelines, ShaderKey};

/// A compute shader that works on a whole texture, volume or list. Its entry point is `cs_main`.
pub struct ComputePass {
    pipeline: wgpu::ComputePipeline,
    group: [u32; 3],
}

impl ComputePass {
    pub fn new(
        pipelines: &Pipelines,
        shader: &ShaderKey,
        constants: &Constants,
        layouts: &[&wgpu::BindGroupLayout],
    ) -> Result<Self, PipelineError> {
        let (pipeline, group) = pipelines.compute(shader, constants, layouts)?;
        Ok(Self { pipeline, group })
    }

    /// Runs the shader for every element of `size`, rounded up to whole workgroups: the shader must leave out what is
    /// beyond. The bind groups are in the order of the layouts.
    pub fn dispatch(&self, pass: &mut wgpu::ComputePass, bind_groups: &[&wgpu::BindGroup], size: [u32; 3]) {
        if size.contains(&0) {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        for (index, bind_group) in (0..).zip(bind_groups) {
            pass.set_bind_group(index, *bind_group, &[]);
        }
        let [x, y, z] = std::array::from_fn(|axis| size[axis].div_ceil(self.group[axis]));
        pass.dispatch_workgroups(x, y, z);
    }
}
