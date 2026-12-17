use egui::load::{
    ImagePoll, SizeHint, SizedTexture, TextureLoadResult, TextureLoader, TexturePoll,
};
use egui::mutex::Mutex;
use std::collections::HashMap;
use std::sync::Arc;

/// Keeps one texture per icon *and size*.
///
/// egui's default loader keeps a single texture per icon, at whatever size was
/// drawn first. A 10 px icon on a config card would then be stretched, and look
/// blurry, when the mixer draws the same icon at 20 px.
#[derive(Default)]
struct SizedTextureLoader {
    cache: Mutex<HashMap<(String, egui::TextureOptions, SizeHint), egui::TextureHandle>>,
}

impl SizedTextureLoader {
    const ID: &'static str = concat!(module_path!(), "::SizedTextureLoader");
}

impl TextureLoader for SizedTextureLoader {
    fn id(&self) -> &str {
        Self::ID
    }

    fn load(
        &self,
        ctx: &egui::Context,
        uri: &str,
        texture_options: egui::TextureOptions,
        size_hint: SizeHint,
    ) -> TextureLoadResult {
        let mut cache = self.cache.lock();
        let key = (uri.to_owned(), texture_options, size_hint);
        if let Some(handle) = cache.get(&key) {
            return Ok(TexturePoll::Ready {
                texture: SizedTexture::from_handle(handle),
            });
        }
        match ctx.try_load_image(uri, size_hint)? {
            ImagePoll::Pending { size } => Ok(TexturePoll::Pending { size }),
            ImagePoll::Ready { image } => {
                let handle = ctx.load_texture(uri, image, texture_options);
                let texture = SizedTexture::from_handle(&handle);
                cache.insert(key, handle);
                Ok(TexturePoll::Ready { texture })
            }
        }
    }

    fn forget(&self, uri: &str) {
        self.cache.lock().retain(|(u, _, _), _| u != uri);
    }

    fn forget_all(&self) {
        self.cache.lock().clear();
    }

    fn byte_size(&self) -> usize {
        self.cache.lock().values().map(|handle| handle.byte_size()).sum()
    }
}

/// Install everything needed to draw the SVG icons. Call once at startup.
pub fn install_icon_loaders(ctx: &egui::Context) {
    egui_extras::install_image_loaders(ctx);
    // Loaders added last are asked first, so this takes over from egui's default.
    if !ctx.is_loader_installed(SizedTextureLoader::ID) {
        ctx.add_texture_loader(Arc::new(SizedTextureLoader::default()));
    }
}

/// Draw a square icon centered on `center`, lined up with the screen's pixels
/// so it stays sharp at display scales like 125%.
pub fn paint_icon(
    ui: &egui::Ui,
    image: egui::Image<'_>,
    center: egui::Pos2,
    size: f32,
    tint: egui::Color32,
) {
    let painter = ui.painter();
    let size = egui::Vec2::splat(painter.round_to_pixel(size));
    let min = painter.round_pos_to_pixels(center - size * 0.5);
    image
        .fit_to_exact_size(size)
        .tint(tint)
        .paint_at(ui, egui::Rect::from_min_size(min, size));
}
