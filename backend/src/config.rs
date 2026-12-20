use std::env;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub host: String,
    pub port: u16,
    pub database_url: String,
    pub jwt_secret: String,
    pub dev_expose_otp: bool,
    pub gemini_api_key: Option<String>,
    pub wa_verify_token: String,
    pub wa_access_token: Option<String>,
    pub wa_phone_number_id: Option<String>,
    pub wa_bridge_url: String,
    pub wa_bridge_secret: String,
}

impl AppConfig {
    pub fn from_env() -> Self {
        let _ = dotenvy::dotenv();
        // Juga cek .env satu folder di atas jika dijalankan dari dalam folder backend/
        let _ = dotenvy::from_filename("../.env");

        let host = env::var("HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("PORT")
            .ok()
            .and_then(|v| v.parse::<u16>().ok())
            .unwrap_or(8080);
        let database_url = env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://wowok.db?mode=rwc".to_string());
        let jwt_secret = env::var("JWT_SECRET")
            .unwrap_or_else(|_| "wowok-dev-jwt-secret-change-me".to_string());
        let dev_expose_otp = env::var("DEV_EXPOSE_OTP")
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or(true);

        let gemini_api_key = env::var("GEMINI_API_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let wa_verify_token = env::var("WA_VERIFY_TOKEN")
            .unwrap_or_else(|_| "wowok-webhook-verify".to_string());
        let wa_access_token = env::var("WA_ACCESS_TOKEN")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let wa_phone_number_id = env::var("WA_PHONE_NUMBER_ID")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let wa_bridge_url = env::var("WA_BRIDGE_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:3001".to_string());
        let wa_bridge_secret = env::var("WA_BRIDGE_SECRET")
            .unwrap_or_else(|_| "wowok-local-wa-bridge-secret".to_string());

        Self {
            host,
            port,
            database_url,
            jwt_secret,
            dev_expose_otp,
            gemini_api_key,
            wa_verify_token,
            wa_access_token,
            wa_phone_number_id,
            wa_bridge_url,
            wa_bridge_secret,
        }
    }
}
