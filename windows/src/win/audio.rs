use crate::args::VolumeAction;
use crate::util::Res;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;

const STEP: f32 = 0.0625;

pub fn set_volume(action: VolumeAction) -> Res<()> {
    let run = || -> windows::core::Result<()> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let device = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            let null = std::ptr::null();
            let set = |level: f32| {
                let level = level.clamp(0.0, 1.0);
                volume.SetMasterVolumeLevelScalar(level, null)?;
                volume.SetMute(level == 0.0, null)
            };
            match action {
                VolumeAction::Up => set(volume.GetMasterVolumeLevelScalar()? + STEP),
                VolumeAction::Down => set(volume.GetMasterVolumeLevelScalar()? - STEP),
                VolumeAction::Set(percent) => set(percent as f32 / 100.0),
                VolumeAction::MuteToggle => volume.SetMute(!volume.GetMute()?.as_bool(), null),
                VolumeAction::MuteOn => volume.SetMute(true, null),
                VolumeAction::MuteOff => volume.SetMute(false, null),
            }
        }
    };
    run().map_err(|e| format!("Failed to change the volume: {}", e.message()))
}
