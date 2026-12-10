//! Platform-specific utilities for launching files, Quick Look, macOS app
//! discovery, archive handling, filesystem metadata, and shell commands.

pub mod apps;
pub mod archive;
pub mod document;
pub mod env;
pub mod fonts;
pub mod fs_meta;
pub mod launch;
pub mod media;
pub mod mime;
pub mod office;
pub mod quicklook;
pub mod shell;
pub mod tools;
pub mod trash;
pub mod video_player;
pub mod zip_reader;

pub use archive::{
    archive_format, archive_stem, extract_archive, is_archive_path, list_archive_entries,
    unique_dest_path,
};
pub use document::{
    PdfDocInfo, PdfPageBitmap, PdfRenderOutput, is_pdf_path, read_pdf_doc_info,
    read_pdf_metadata_rows, render_pdf_bytes_png_fallback, render_pdf_page_png_fallback,
    render_pdf_page_rgba, render_pdf_page_rgba_from_bytes,
};
pub use fonts::{
    DiscoveredFont, discover_system_fonts, find_default_monospace_font_bytes,
    is_valid_sfnt_font_bytes, read_validated_font_bytes, resolve_and_validate_font,
};
pub use env::{
    build_shell_command, default_root_dir, expand_home_path, expand_home_path_with_base,
    maozi_config_dir, shell_quote, user_config_base_dir, user_home_dir, yazi_config_dir,
    yazi_socket_temp_root,
};
pub use fs_meta::{
    default_app_for_path, file_identity, format_system_time_meta, format_unix_perms,
    home_directory, local_gmt_offset_secs, symlink_path, trash_directory,
};
pub use launch::{
    KNOWN_TERMINAL_APPS, default_terminal_app, open_shell_in_terminal, open_with_application,
    open_with_default, reveal_in_finder,
};
pub use apps::list_applications_for_path;
pub use mime::guess_mime_for_path;
pub use media::{
    DecodedPlatformImage, VideoProbe, decode_image_with_platform, extract_video_first_frame_png,
    is_disk_image_path, is_image_metadata_path, is_svg_path, is_video_path,
    parse_svg_dimensions_str, read_disk_image_metadata_rows, read_image_metadata_rows,
    read_svg_metadata_rows, read_video_probe, render_svg_to_png_bytes, video_mime,
};
pub use office::{
    OfficePreviewContent, extract_office_preview, is_office_path, office_format_label,
    read_office_metadata_rows,
};
pub use quicklook::{QuickLookHandle, toggle_quick_look};
pub use shell::{describe_file_with_tool, query_zoxide, run_shell_command};
pub use tools::{find_tool, find_tool_with_overrides, set_tool_overrides};
pub use trash::{
    TrashBeforeSnapshot, TrashedMatch, map_dir_identities, match_trashed_items,
    restore_trashed_batch, restore_trashed_item, snapshot_dir_entries, snapshot_trash_before,
    trash_files_dir, trash_info_dir,
};
pub use video_player::{
    PlatformVideoPlayer, VideoFrame, VideoStreamMeta, probe_video_stream, scaled_even_dimensions,
};
