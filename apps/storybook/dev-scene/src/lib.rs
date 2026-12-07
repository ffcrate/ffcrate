#[cfg(all(
    feature = "live",
    debug_assertions,
    not(any(target_os = "ios", target_os = "android"))
))]
ffcrate::export_scene!(ffcrate_gallery_scene::Gallery);

#[cfg(all(
    feature = "live",
    debug_assertions,
    any(target_os = "ios", target_os = "android")
))]
ffcrate::export_scene!(ffcrate_gallery_scene::MobileGallery);
