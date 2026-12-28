//! Explicit tool -> domain executor routing for the typed IPC layer.
//!
//! `ROUTER_TOOLS` is frozen against the 40 executable handlers in
//! `docs/rust-rewrite/baseline-manifest.json`; the Python contract test compares
//! the two sets so a new tool cannot silently lose its executor.

use std::{collections::HashMap, sync::Arc};

use tinypix_core::{
    JobExecutor, JobProgress, JobRequest, PortablePaths, Result, TinyPixError, jobs::BoxFuture,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

const VIDEO_ROUTES: [&str; 12] = [
    "video.convert",
    "video.compress",
    "video.gif",
    "video.trim",
    "video.split",
    "video.merge",
    "video.geometry",
    "video.speed-volume",
    "video.audio",
    "video.overlay",
    "video.frames",
    "video.metadata",
];

const IMAGE_ROUTES: [&str; 11] = [
    "image.resize",
    "image.crop",
    "image.transform",
    "image.convert",
    "image.compress",
    "image.color",
    "image.watermark",
    "image.exif",
    "image.collage",
    "image.batch",
    "image.background",
];

const IDPHOTO_ROUTES: [&str; 3] = ["idphoto.create", "idphoto.check", "idphoto.print"];

/// Frozen registry: exactly the 40 executable oracle handlers (P3 + P4a + P4b + P5).
pub const ROUTER_TOOLS: [&str; 40] = [
    "video.convert",
    "video.compress",
    "video.gif",
    "video.trim",
    "video.split",
    "video.merge",
    "video.geometry",
    "video.speed-volume",
    "video.audio",
    "video.overlay",
    "video.frames",
    "video.metadata",
    "image.resize",
    "image.crop",
    "image.transform",
    "image.convert",
    "image.compress",
    "image.color",
    "image.watermark",
    "image.exif",
    "image.collage",
    "image.batch",
    "image.background",
    "idphoto.create",
    "idphoto.check",
    "idphoto.print",
    "pdf.merge",
    "pdf.split",
    "pdf.reorder",
    "pdf.rotate",
    "pdf.watermark",
    "pdf.to-image",
    "pdf.from-image",
    "pdf.compress",
    "code.scan",
    "code.generate",
    "capture.record",
    "file.rename",
    "file.hash",
    "file.metadata",
];

/// Single `JobExecutor` facade handed to `start_queue`; the queue stays
/// domain-agnostic and the Tauri shell never needs to know which crate owns a tool.
pub struct ExecutorRouter {
    routes: HashMap<&'static str, Arc<dyn JobExecutor>>,
}

impl ExecutorRouter {
    pub fn new(paths: PortablePaths) -> Self {
        let video = tinypix_media_video::video_executor(paths.clone());
        let image = tinypix_media_image::image_executor();
        let idphoto = tinypix_media_idphoto::idphoto_executor(paths.clone());
        let pdf = tinypix_media_pdf::pdf_executor(paths.clone());
        let toolbox = tinypix_media_tools::toolbox_executor(paths);

        let mut routes: HashMap<&'static str, Arc<dyn JobExecutor>> = HashMap::new();
        for id in VIDEO_ROUTES {
            routes.insert(id, Arc::clone(&video));
        }
        for id in IMAGE_ROUTES {
            routes.insert(id, Arc::clone(&image));
        }
        for id in IDPHOTO_ROUTES {
            routes.insert(id, Arc::clone(&idphoto));
        }
        for id in tinypix_media_pdf::PDF_TOOLS {
            routes.insert(id, Arc::clone(&pdf));
        }
        for id in tinypix_media_tools::TOOLBOX_TOOLS {
            routes.insert(id, Arc::clone(&toolbox));
        }
        Self { routes }
    }

    pub fn len(&self) -> usize {
        self.routes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub fn has(&self, tool_id: &str) -> bool {
        self.routes.contains_key(tool_id)
    }
}

impl JobExecutor for ExecutorRouter {
    fn execute(
        &self,
        request: &JobRequest,
        cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>> {
        match self.routes.get(request.tool_id.as_str()) {
            Some(executor) => executor.execute(request, cancel, progress),
            None => {
                let tool_id = request.tool_id.clone();
                Box::pin(async move { Err(TinyPixError::UnsupportedTool(tool_id)) })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn portable() -> PortablePaths {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("portable.flag");
        // Keep the tempdir alive for the duration of the test by leaking it:
        // PortablePaths only stores the root and tests here do not touch the disk.
        let root = dir.keep();
        PortablePaths::from_root(root).expect("portable root")
    }

    #[test]
    fn router_covers_exactly_the_40_frozen_executable_tools() {
        let mut owned: Vec<&str> = Vec::new();
        owned.extend(VIDEO_ROUTES);
        owned.extend(IMAGE_ROUTES);
        owned.extend(IDPHOTO_ROUTES);
        owned.extend(tinypix_media_pdf::PDF_TOOLS);
        owned.extend(tinypix_media_tools::TOOLBOX_TOOLS);
        assert_eq!(owned.len(), 40);
        let owned_set: HashSet<&str> = owned.iter().copied().collect();
        assert_eq!(owned_set.len(), 40);
        let frozen: HashSet<&str> = ROUTER_TOOLS.iter().copied().collect();
        assert_eq!(frozen.len(), 40);
        assert_eq!(frozen, owned_set);
        for id in ROUTER_TOOLS {
            assert!(tinypix_core::tools::get(id).is_ok(), "{id}");
        }
    }

    #[test]
    fn router_resolves_every_tool_and_rejects_unknown() {
        let router = ExecutorRouter::new(portable());
        assert_eq!(router.len(), 40);
        assert!(!router.is_empty());
        for id in ROUTER_TOOLS {
            assert!(router.has(id), "{id}");
        }
        assert!(!router.has("ocr.image"));
    }

    #[tokio::test]
    async fn dispatch_of_unrouted_tool_returns_typed_error() {
        let router = ExecutorRouter::new(portable());
        let mut request = JobRequest::new(
            "video.convert",
            vec!["a.mp4".into()],
            "out",
            serde_json::json!({}),
        )
        .expect("valid request");
        request.tool_id = "ocr.image".into();
        let (tx, _rx) = mpsc::channel(1);
        let outcome = router.execute(&request, CancellationToken::new(), tx).await;
        match outcome {
            Err(TinyPixError::UnsupportedTool(id)) => assert_eq!(id, "ocr.image"),
            Err(other) => panic!("unexpected error: {other}"),
            Ok(_) => panic!("unrouted tool must fail"),
        }
    }
}
