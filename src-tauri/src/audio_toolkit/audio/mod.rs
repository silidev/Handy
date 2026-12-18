// Re-export all audio components
mod decode;
mod device;
mod sink;
mod utils;
mod visualizer;

pub use decode::decode_audio_file;
pub use device::{list_output_devices, output_device_name, OutputDeviceInfo};
pub use sink::{
    frame_rms_db, AudioFrameCallback, CaptureSink, CaptureVad, CapturedAudio, GateStateCallback,
    LevelCallback, MicLevelCallback, SampleBuffer, VadPolicy,
};
pub use utils::{read_wav_samples, save_wav_file, verify_wav_file};
pub use visualizer::AudioVisualiser;
