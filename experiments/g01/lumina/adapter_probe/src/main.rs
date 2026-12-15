//! Reports the wgpu adapter that Lumina 0.5.0's Vello backend selects.
//!
//! `luminafx-renderer` 0.5.0 constructs `wgpu` with `Backends::all()`,
//! `Dx12Compiler::Fxc`, and requests an adapter with
//! `force_fallback_adapter: true`, then creates Vello with `use_cpu: true`.
//! This probe mirrors that request and prints the real adapter description.

fn describe(adapter: &wgpu::Adapter) -> String {
    let info = adapter.get_info();
    format!(
        "name={:?} backend={:?} device_type={:?} driver={:?} driver_info={:?} vendor=0x{:04x} device=0x{:04x}",
        info.name,
        info.backend,
        info.device_type,
        info.driver,
        info.driver_info,
        info.vendor,
        info.device,
    )
}

fn main() {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::all(),
        dx12_shader_compiler: wgpu::Dx12Compiler::Fxc,
        ..Default::default()
    });

    let all = instance.enumerate_adapters(wgpu::Backends::all());
    println!("enumerated_adapters={}", all.len());
    for adapter in &all {
        println!("adapter: {}", describe(adapter));
    }

    let selected = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::None,
        compatible_surface: None,
        force_fallback_adapter: true,
    }));
    match selected {
        Some(adapter) => {
            println!("selected_fallback_adapter: {}", describe(&adapter));
            let device = pollster::block_on(adapter.request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("autov-g01-adapter-probe"),
                    required_features: wgpu::Features::empty(),
                    required_limits: wgpu::Limits::downlevel_defaults(),
                },
                None,
            ));
            match device {
                Ok(_) => println!("device_created=true"),
                Err(error) => println!("device_created=false error={error}"),
            }
        }
        None => println!("selected_fallback_adapter=none"),
    }
}
