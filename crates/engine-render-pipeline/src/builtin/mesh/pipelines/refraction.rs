//! Lazily wrap a custom fragment entry point for the submerged draw. Work on
//! validated IR: parameter names, interpolators, early returns, derivatives and
//! a user-written fragment depth are all part of the material's contract.
use super::{HDR_FORMAT, MeshPipeline, MeshRenderer, mesh_pipeline, mesh_program, scoped};
use crate::builtin::mesh::{MeshViewState, SceneMesh};
use crate::error::{Context, Error, Result, ensure};
use crate::shader::validate_wgsl;
use naga::{
    Binding, BuiltIn, Expression, Function, FunctionArgument, Handle, Module, Span, Statement,
    Type, TypeInner,
};

impl MeshRenderer {
    /// A cached custom program owns its replay pipeline. Evicting the program
    /// or changing its source evicts the matching wrapper with it.
    pub(crate) fn prepare_submerged(
        &self,
        device: &wgpu::Device,
        state: &MeshViewState,
        meshes: &[SceneMesh<'_>],
    ) -> Result<()> {
        for batch in state.transparent.iter().filter(|b| !b.lit) {
            let program = self
                .by_id(batch.program)
                .context("missing transparent program")?;
            if program.submerged.get().is_some() {
                continue;
            }
            let mesh = &meshes[batch.source];
            let source = mesh.shader.context("missing transparent shader")?;
            // The source cache interns an explicitly supplied built-in and
            // the default material under the same ID. It already filters once.
            if source == crate::shader::LIT_WGSL {
                program
                    .submerged
                    .get_or_init(|| program.transparent.clone());
                continue;
            }
            // Shared imports expand once. Custom programs can omit lighting.
            let source = format!("{source}\n#import engine::lighting\n");
            let composed = mesh_program(device, &source, state.indirect)?;
            let module = wrap(&composed).with_context(|| format!("submerged mesh {}", mesh.id))?;
            let layout = if state.indirect {
                self.indirect_pipeline_layout
                    .as_ref()
                    .context("missing indirect layout")?
            } else {
                &self.pipeline_layout
            };
            let pipeline = scoped(device, || {
                let label = "submerged custom material";
                let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some(label),
                    source: wgpu::ShaderSource::Naga(std::borrow::Cow::Owned(module)),
                });
                Ok(mesh_pipeline(
                    device,
                    MeshPipeline {
                        label,
                        layout,
                        module: &module,
                        target: Some((HDR_FORMAT, Some(wgpu::BlendState::ALPHA_BLENDING))),
                        depth_write: false,
                        masked: false,
                        uv2: false,
                        entry: "vs_main",
                    },
                ))
            })?;
            // Scene encoding is exclusive. If another preparation populated
            // the slot, its pipeline corresponds to exactly the same program.
            program.submerged.get_or_init(|| pipeline);
        }
        Ok(())
    }
}

type Value = Handle<Expression>;

fn expression(entry: &mut Function, expr: Expression) -> Value {
    let start = entry.expressions.len();
    let value = entry.expressions.append(expr, Span::UNDEFINED);
    entry.body.push(
        Statement::Emit(entry.expressions.range_from(start)),
        Span::UNDEFINED,
    );
    value
}

fn member(entry: &mut Function, base: Value, index: usize) -> Value {
    expression(
        entry,
        Expression::AccessIndex {
            base,
            index: index as u32,
        },
    )
}

fn call(entry: &mut Function, function: Handle<Function>, arguments: Vec<Value>) -> Value {
    let value = entry
        .expressions
        .append(Expression::CallResult(function), Span::UNDEFINED);
    entry.body.push(
        Statement::Call {
            function,
            arguments,
            result: Some(value),
        },
        Span::UNDEFINED,
    );
    value
}

fn is_position(binding: &Option<Binding>) -> bool {
    matches!(binding, Some(Binding::BuiltIn(BuiltIn::Position { .. })))
}

// Preserve direct and struct inputs. A constant-colour material may have no
// inputs at all. Supply the pixel position only to the wrapper in that case.
fn position(module: &Module, entry: &mut Function, args: &[Value], vec4: Handle<Type>) -> Value {
    for (index, arg) in entry.arguments.iter().enumerate() {
        if is_position(&arg.binding) {
            return args[index];
        }
        if let TypeInner::Struct { members, .. } = &module.types[arg.ty].inner
            && let Some(field) = members.iter().position(|m| is_position(&m.binding))
        {
            return member(entry, args[index], field);
        }
    }
    let index = entry.arguments.len() as u32;
    entry.arguments.push(FunctionArgument {
        name: None,
        ty: vec4,
        binding: Some(Binding::BuiltIn(BuiltIn::Position { invariant: false })),
    });
    entry
        .expressions
        .append(Expression::FunctionArgument(index), Span::UNDEFINED)
}

// A material can return the colour directly or a struct with colour, depth
// and sample mask. Preserve every other field and test the depth it returns.
fn filter_output(
    module: &Module,
    entry: &mut Function,
    filter: Handle<Function>,
    output: Value,
    pos: Value,
) -> Result<Value> {
    let ty = entry
        .result
        .as_ref()
        .context("transparent shader returns no colour")?
        .ty;
    let mut depth = None;
    let mut channels = Vec::new();
    let mut color = output;
    let mut location = None;
    if let TypeInner::Struct { members, .. } = &module.types[ty].inner {
        for (i, field) in members.iter().enumerate() {
            let value = member(entry, output, i);
            channels.push(value);
            match field.binding.as_ref() {
                Some(Binding::Location { location: 0, .. }) => {
                    location = Some(i);
                    color = value;
                }
                Some(Binding::BuiltIn(BuiltIn::FragDepth)) => depth = Some(value),
                _ => {}
            }
        }
        ensure!(
            location.is_some(),
            "transparent shader has no colour at location 0"
        );
    }
    let xyz = vec![
        member(entry, pos, 0),
        member(entry, pos, 1),
        depth.unwrap_or_else(|| member(entry, pos, 2)),
    ];
    let frag = expression(
        entry,
        Expression::Compose {
            ty: module.functions[filter].arguments[1].ty,
            components: xyz,
        },
    );
    let filtered = call(entry, filter, vec![color, frag]);
    if let Some(index) = location {
        channels[index] = filtered;
        Ok(expression(
            entry,
            Expression::Compose {
                ty,
                components: channels,
            },
        ))
    } else {
        Ok(filtered)
    }
}

fn wrap(source: &str) -> Result<Module> {
    let mut module = validate_wgsl(source)?;
    let filter = module
        .functions
        .iter()
        .find_map(|(id, f)| (f.name.as_deref() == Some("engine_submerged")).then_some(id))
        .context("missing submerged fragment filter")?;
    let index = module
        .entry_points
        .iter()
        .position(|e| e.name == "fs_main" && e.stage == naga::ShaderStage::Fragment)
        .context("missing transparent fragment entry point")?;
    let mut original = std::mem::take(&mut module.entry_points[index].function);
    let mut entry = Function {
        name: original.name.take(),
        arguments: original.arguments.clone(),
        result: original.result.clone(),
        ..Default::default()
    };
    for arg in &mut original.arguments {
        arg.binding = None;
    }
    if let Some(result) = &mut original.result {
        result.binding = None;
    }
    let material = module.functions.append(original, Span::UNDEFINED);
    let args: Vec<_> = (0..entry.arguments.len())
        .map(|i| {
            entry
                .expressions
                .append(Expression::FunctionArgument(i as u32), Span::UNDEFINED)
        })
        .collect();
    let vec4 = module.functions[filter].arguments[0].ty;
    let pos = position(&module, &mut entry, &args, vec4);
    let output = call(&mut entry, material, args);
    let value = filter_output(&module, &mut entry, filter, output, pos)?;
    entry
        .body
        .push(Statement::Return { value: Some(value) }, Span::UNDEFINED);
    module.entry_points[index].function = entry;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(&module)
    .map_err(|e| Error::Wgsl(e.emit_to_string(source)))?;
    Ok(module)
}
