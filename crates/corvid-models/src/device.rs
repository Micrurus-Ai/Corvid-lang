//! Where a model computes: the GPU through Metal in a corvid built with
//! it, otherwise the CPU. Every model kind that runs on candle chooses here.

use candle_core::Device;

/// What generates a model's answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComputeDevice {
    Cpu,
    /// The GPU, through Metal on macOS, in a corvid built with `metal`.
    Metal,
}

impl ComputeDevice {
    pub fn name(self) -> &'static str {
        match self {
            ComputeDevice::Cpu => "cpu",
            ComputeDevice::Metal => "metal",
        }
    }
}

/// The GPU through Metal in a corvid built with it, otherwise the CPU. A
/// Mac whose GPU Metal cannot open (a virtual machine without one) answers
/// on the CPU, and each answer says which device it came from.
pub(crate) fn compute_device() -> (Device, ComputeDevice) {
    #[cfg(all(feature = "metal", target_os = "macos"))]
    if let Ok(device) = Device::new_metal(0) {
        return (device, ComputeDevice::Metal);
    }
    (Device::Cpu, ComputeDevice::Cpu)
}


#[cfg(test)]
mod tests {
    use super::*;

    /// The GPU answers when the build has Metal and the Mac can open it;
    /// otherwise the CPU does, and the answer says so.
    #[test]
    fn answers_come_from_metal_when_it_is_built_and_present() {
        let (_, kind) = compute_device();
        #[cfg(all(feature = "metal", target_os = "macos"))]
        assert_eq!(kind == ComputeDevice::Metal, Device::new_metal(0).is_ok());
        #[cfg(not(all(feature = "metal", target_os = "macos")))]
        assert_eq!(kind, ComputeDevice::Cpu);
    }
}
