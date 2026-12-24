mod commands;

use commands::{
    contains_images, copy_image_to_wanna_edit, map_images, move_image_pair_to_wanna_delete,
};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            contains_images,
            map_images,
            copy_image_to_wanna_edit,
            move_image_pair_to_wanna_delete
        ])
        .setup(|_| Ok(()))
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
