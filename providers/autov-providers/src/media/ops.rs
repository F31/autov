use super::FfmpegMediaProvider;
use autov_contracts::error::CoreResult;
use autov_contracts::media_ops::{MediaOpRequest, MediaOpResult};
use autov_contracts::ports::{
    CancelToken, MediaConcatProvider, MediaCutProvider, MediaDecodeProvider, MediaOpsProvider,
    MediaOverlayProvider, MediaSubtitleProvider, MediaTransitionProvider,
};

impl MediaOpsProvider for FfmpegMediaProvider {
    fn execute(&self, request: &MediaOpRequest, cancel: &CancelToken) -> CoreResult<MediaOpResult> {
        match request {
            MediaOpRequest::Decode { request } => Ok(MediaOpResult::Decode {
                result: self.decode_frames(request, cancel)?,
            }),
            MediaOpRequest::Cut { request } => Ok(MediaOpResult::Cut {
                result: self.cut_video(request, cancel)?,
            }),
            MediaOpRequest::Concat { request } => Ok(MediaOpResult::Concat {
                result: self.concat_videos(request, cancel)?,
            }),
            MediaOpRequest::Transition { request } => Ok(MediaOpResult::Transition {
                result: self.transition_videos(request, cancel)?,
            }),
            MediaOpRequest::Overlay { request } => Ok(MediaOpResult::Overlay {
                result: self.overlay_image(request, cancel)?,
            }),
            MediaOpRequest::Subtitle { request } => Ok(MediaOpResult::Subtitle {
                result: self.render_subtitles(request, cancel)?,
            }),
            MediaOpRequest::ProbeEncoders => Ok(MediaOpResult::ProbeEncoders {
                report: self.probe_video_encoders(cancel)?,
            }),
        }
    }
}
