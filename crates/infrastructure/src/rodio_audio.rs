use std::fs::File;
use std::io::{BufReader, Cursor};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use klok_application::AppError;
use klok_application::ports::{
    AudioOutput, AudioOutputDevice, AudioPlayRequest, AudioPlaybackHandle, AudioSource,
};
use klok_domain::validate_volume;
use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::decoder::DecoderError;
use rodio::source::Source;
use rodio::{Decoder, DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, Player};

/// Formats confirmed by the Rodio/Symphonia build and accepted by the media
/// scanner.
pub const SUPPORTED_AUDIO_FORMATS: &[&str] = &["wav", "mp3", "flac", "ogg"];

/// Free-of-rights sound generated for Klok, embedded so an alarm can still
/// ring when its configured file is missing or corrupt.
static FALLBACK_ALARM_WAV: &[u8] = include_bytes!("../assets/fallback-alarm.wav");

/// Basic decoded properties returned by [`probe_audio_file`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedAudioInfo {
    pub channels: u16,
    pub sample_rate: u32,
    pub total_duration_ms: Option<u64>,
}

/// Opens and decodes the first packet of a local file without requiring an
/// output device. Used to validate codec support and diagnose decoder errors.
pub fn probe_audio_file(path: &Path) -> Result<DecodedAudioInfo, AppError> {
    let file = File::open(path).map_err(|error| map_open_error(path, error))?;
    let metadata = file
        .metadata()
        .map_err(|error| map_open_error(path, error))?;
    if !metadata.is_file() {
        return Err(AppError::UnsupportedMediaFormat(display_path(path)));
    }
    let byte_len = metadata.len();
    let hint = extension_hint(path);
    let mut builder = Decoder::<BufReader<File>>::builder()
        .with_data(BufReader::new(file))
        .with_byte_len(byte_len)
        .with_seekable(true);
    if let Some(hint) = hint.as_deref() {
        builder = builder.with_hint(hint);
    }
    let decoder = builder
        .build()
        .map_err(|error| map_decoder_error(&display_path(path), error))?;
    Ok(DecodedAudioInfo {
        channels: decoder.channels().get(),
        sample_rate: decoder.sample_rate().get(),
        total_duration_ms: decoder
            .total_duration()
            .map(|duration| u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)),
    })
}

/// Rodio/CPAL output adapter with an embedded fallback source.
///
/// A single output stream is opened lazily and shared by independent players,
/// so stopping one player (for example the preview) cannot silence another
/// (for example an active alarm). Blocking device opening and decoding run in
/// `spawn_blocking`.
pub struct RodioAudioOutput {
    state: Arc<Mutex<OutputState>>,
}

impl Default for RodioAudioOutput {
    fn default() -> Self {
        Self::new()
    }
}

impl RodioAudioOutput {
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(OutputState {
                sink: None,
                stream_error: Arc::new(Mutex::new(None)),
            })),
        }
    }

    fn play_blocking(
        &self,
        request: &AudioPlayRequest,
    ) -> Result<Arc<dyn AudioPlaybackHandle>, AppError> {
        validate_volume(request.volume)?;
        let mut state = self
            .state
            .lock()
            .map_err(|_| AppError::AudioPlayback("audio output lock poisoned".to_owned()))?;

        match &request.source {
            AudioSource::File(path) => {
                let file = File::open(path).map_err(|error| map_open_error(path, error))?;
                let metadata = file
                    .metadata()
                    .map_err(|error| map_open_error(path, error))?;
                if !metadata.is_file() {
                    return Err(AppError::UnsupportedMediaFormat(display_path(path)));
                }
                let byte_len = metadata.len();
                let hint = extension_hint(path);
                let mut builder = Decoder::<BufReader<File>>::builder()
                    .with_data(BufReader::new(file))
                    .with_byte_len(byte_len)
                    .with_seekable(true);
                if let Some(hint) = hint.as_deref() {
                    builder = builder.with_hint(hint);
                }
                if request.looped {
                    let decoder = builder
                        .build_looped()
                        .map_err(|error| map_decoder_error(&display_path(path), error))?;
                    start_player(&mut state, decoder, request)
                } else {
                    let decoder = builder
                        .build()
                        .map_err(|error| map_decoder_error(&display_path(path), error))?;
                    start_player(&mut state, decoder, request)
                }
            }
            AudioSource::Fallback => {
                let byte_len = u64::try_from(FALLBACK_ALARM_WAV.len()).unwrap_or(u64::MAX);
                let builder = Decoder::<Cursor<&'static [u8]>>::builder()
                    .with_data(Cursor::new(FALLBACK_ALARM_WAV))
                    .with_byte_len(byte_len)
                    .with_seekable(true)
                    .with_hint("wav");
                if request.looped {
                    let decoder = builder
                        .build_looped()
                        .map_err(|error| map_decoder_error("embedded fallback sound", error))?;
                    start_player(&mut state, decoder, request)
                } else {
                    let decoder = builder
                        .build()
                        .map_err(|error| map_decoder_error("embedded fallback sound", error))?;
                    start_player(&mut state, decoder, request)
                }
            }
        }
    }
}

#[async_trait]
impl AudioOutput for RodioAudioOutput {
    async fn list_output_devices(&self) -> Result<Vec<AudioOutputDevice>, AppError> {
        tokio::task::spawn_blocking(list_output_devices_blocking)
            .await
            .map_err(|error| {
                AppError::AudioPlayback(format!("audio device enumeration task failed: {error}"))
            })?
    }

    async fn play(
        &self,
        request: AudioPlayRequest,
    ) -> Result<Arc<dyn AudioPlaybackHandle>, AppError> {
        validate_volume(request.volume)?;
        let output = self.clone_for_blocking();
        tokio::task::spawn_blocking(move || output.play_blocking(&request))
            .await
            .map_err(|error| {
                AppError::AudioPlayback(format!("audio playback task failed: {error}"))
            })?
    }
}

impl RodioAudioOutput {
    fn clone_for_blocking(&self) -> Self {
        Self {
            state: self.state.clone(),
        }
    }
}

struct OutputState {
    sink: Option<MixerDeviceSink>,
    stream_error: Arc<Mutex<Option<String>>>,
}

impl OutputState {
    fn ensure_sink(&mut self) -> Result<&MixerDeviceSink, AppError> {
        let stream_error = self
            .stream_error
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        if stream_error.is_some() {
            // The device may have been unplugged. Drop the old stream and try
            // to reopen it on the next playback attempt.
            self.sink = None;
        }
        if self.sink.is_none() {
            let error_slot = self.stream_error.clone();
            let error_callback = move |error: rodio::cpal::Error| {
                if let Ok(mut slot) = error_slot.lock() {
                    *slot = Some(error.to_string());
                }
            };
            let builder = DeviceSinkBuilder::from_default_device()
                .map_err(map_sink_error)?
                .with_error_callback(error_callback);
            let mut sink = builder.open_sink_or_fallback().map_err(|error| {
                if stream_error.is_some() {
                    let mut message = error.to_string();
                    if let Some(previous) = &stream_error {
                        message = format!("{message} (previous stream error: {previous})");
                    }
                    AppError::AudioDeviceUnavailable(message)
                } else {
                    map_sink_error(error)
                }
            })?;
            sink.log_on_drop(false);
            self.sink = Some(sink);
        }
        self.sink.as_ref().ok_or_else(|| {
            AppError::AudioDeviceUnavailable("no audio output device available".to_owned())
        })
    }
}

fn start_player<S>(
    state: &mut OutputState,
    source: S,
    request: &AudioPlayRequest,
) -> Result<Arc<dyn AudioPlaybackHandle>, AppError>
where
    S: Source<Item = f32> + Send + 'static,
{
    let sink = state.ensure_sink()?;
    let player = Player::connect_new(sink.mixer());
    player.set_volume(request.volume);
    if request.fade_in_ms > 0 {
        player.append(source.fade_in(Duration::from_millis(u64::from(request.fade_in_ms))));
    } else {
        player.append(source);
    }
    Ok(Arc::new(RodioPlaybackHandle {
        player,
        stopped: AtomicBool::new(false),
    }))
}

struct RodioPlaybackHandle {
    player: Player,
    stopped: AtomicBool,
}

impl AudioPlaybackHandle for RodioPlaybackHandle {
    fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        self.player.stop();
    }

    fn set_volume(&self, volume: f32) {
        if volume.is_finite() {
            self.player.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    fn is_finished(&self) -> bool {
        self.stopped.load(Ordering::SeqCst) || self.player.empty()
    }
}

fn list_output_devices_blocking() -> Result<Vec<AudioOutputDevice>, AppError> {
    let host = rodio::cpal::default_host();
    let default_id = host
        .default_output_device()
        .and_then(|device| device.id().ok().map(|id| id.to_string()));
    let devices = host
        .output_devices()
        .map_err(|error| AppError::AudioDeviceUnavailable(error.to_string()))?;

    let mut listed = Vec::new();
    for device in devices {
        let id = device
            .id()
            .map(|id| id.to_string())
            .unwrap_or_else(|_| device.to_string());
        let name = device
            .description()
            .map(|description| description.name().to_owned())
            .unwrap_or_else(|_| device.to_string());
        let is_default = default_id.as_deref() == Some(id.as_str());
        listed.push(AudioOutputDevice {
            id,
            name,
            is_default,
        });
    }
    Ok(normalize_output_devices(listed))
}

/// ALSA exposes plugin pseudo-devices alongside real hardware. They are not
/// useful as output choices and make the settings list noisy.
const ALSA_PLUGIN_IDS: &[&str] = &[
    "null",
    "lavrate",
    "samplerate",
    "speexrate",
    "jack",
    "oss",
    "pipewire",
    "pulse",
    "speex",
    "upmix",
    "vdownmix",
    "usbstream",
];

fn is_alsa_plugin_device(id: &str) -> bool {
    let Some(pcm_id) = id.strip_prefix("alsa:") else {
        return false;
    };
    let pcm_name = pcm_id.split(':').next().unwrap_or(pcm_id);
    ALSA_PLUGIN_IDS.contains(&pcm_name)
}

/// Removes ALSA plugin pseudo-devices, collapses duplicate display names
/// (channel-layout and hw/plughw aliases of the same card) and keeps the
/// default device first.
fn normalize_output_devices(listed: Vec<AudioOutputDevice>) -> Vec<AudioOutputDevice> {
    let mut normalized: Vec<AudioOutputDevice> = Vec::new();
    for mut device in listed {
        if is_alsa_plugin_device(&device.id) {
            continue;
        }
        device.name = device.name.trim().to_owned();
        if device.name.is_empty() {
            continue;
        }
        let name_key = device.name.to_lowercase();
        if let Some(existing) = normalized
            .iter_mut()
            .find(|candidate| candidate.name.to_lowercase() == name_key)
        {
            if device.is_default && !existing.is_default {
                existing.id = device.id;
                existing.is_default = true;
            }
            continue;
        }
        normalized.push(device);
    }
    normalized.sort_by_key(|device| !device.is_default);
    normalized
}

fn extension_hint(path: &Path) -> Option<String> {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| extension.to_ascii_lowercase())
}

fn map_sink_error(error: DeviceSinkError) -> AppError {
    match error {
        DeviceSinkError::NoDevice => {
            AppError::AudioDeviceUnavailable("no audio output device available".to_owned())
        }
        other => AppError::AudioDeviceUnavailable(other.to_string()),
    }
}

fn map_open_error(path: &Path, error: std::io::Error) -> AppError {
    let display = display_path(path);
    match error.kind() {
        std::io::ErrorKind::NotFound => AppError::PathNotFound(display),
        std::io::ErrorKind::PermissionDenied => AppError::PermissionDenied(display),
        _ => AppError::AudioPlayback(format!("{display}: {error}")),
    }
}

fn map_decoder_error(source: &str, error: DecoderError) -> AppError {
    match error {
        DecoderError::IoError(message) => AppError::AudioPlayback(format!("{source}: {message}")),
        other => AppError::AudioDecoder(format!("{source}: {other}")),
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, name: &str, is_default: bool) -> AudioOutputDevice {
        AudioOutputDevice {
            id: id.to_owned(),
            name: name.to_owned(),
            is_default,
        }
    }

    #[test]
    fn normalize_removes_alsa_plugin_pseudo_devices() {
        let listed = vec![
            device("alsa:null", "Discard all samples", false),
            device("alsa:lavrate", "Rate Converter Plugin", false),
            device("alsa:pipewire", "PipeWire Sound Server", false),
            device("alsa:pulse", "PulseAudio Sound Server", false),
            device("alsa:upmix", "Plugin for channel upmix", false),
            device("alsa:usbstream:CARD=PCH", "HDA Intel PCH", false),
            device("alsa:default", "Default ALSA Output", true),
            device(
                "alsa:sysdefault:CARD=PCH",
                "HDA Intel PCH, ALC3204 Analog",
                false,
            ),
        ];

        let normalized = normalize_output_devices(listed);

        let ids: Vec<&str> = normalized.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, vec!["alsa:default", "alsa:sysdefault:CARD=PCH"]);
    }

    #[test]
    fn normalize_collapses_duplicate_names_and_puts_default_first() {
        let listed = vec![
            device(
                "alsa:front:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC3204 Analog",
                false,
            ),
            device(
                "alsa:surround71:CARD=PCH,DEV=0",
                "HDA Intel PCH, ALC3204 Analog",
                false,
            ),
            device("alsa:hdmi:CARD=PCH,DEV=0", "HDA Intel PCH, HDMI 0", false),
            device("alsa:plughw:CARD=0,DEV=3", "HDA Intel PCH, HDMI 0", false),
            device("alsa:default", "Default ALSA Output", true),
        ];

        let normalized = normalize_output_devices(listed);

        let ids: Vec<&str> = normalized.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "alsa:default",
                "alsa:front:CARD=PCH,DEV=0",
                "alsa:hdmi:CARD=PCH,DEV=0"
            ]
        );
        assert!(normalized[0].is_default);
        assert!(normalized[1..].iter().all(|entry| !entry.is_default));
    }

    #[test]
    fn normalize_preserves_other_platforms_and_promotes_duplicate_default() {
        let listed = vec![
            device("wasapi:{speakers}", "Alto-falantes internos", false),
            device("alsa:default", "HDA Intel PCH, ALC3204 Analog", true),
            device(
                "alsa:sysdefault:CARD=PCH",
                "HDA Intel PCH, ALC3204 Analog",
                false,
            ),
        ];

        let normalized = normalize_output_devices(listed);

        let ids: Vec<&str> = normalized.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids, vec!["alsa:default", "wasapi:{speakers}"]);
    }

    #[test]
    fn normalize_skips_blank_names() {
        let normalized = normalize_output_devices(vec![
            device("alsa:default", "   ", true),
            device("alsa:front:CARD=PCH,DEV=0", "HDA Intel PCH", false),
        ]);

        assert_eq!(normalized.len(), 1);
        assert_eq!(normalized[0].id, "alsa:front:CARD=PCH,DEV=0");
    }
}
