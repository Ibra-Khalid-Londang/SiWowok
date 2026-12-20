pub mod ledger;
pub mod updater;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            ledger::get_runtime_info,
            ledger::format_rupiah_native,
            updater::check_version_newer,
            updater::validate_release_url
        ])
        .run(tauri::generate_context!())
        .expect("Gagal menjalankan aplikasi Tauri SiWowok");
}
