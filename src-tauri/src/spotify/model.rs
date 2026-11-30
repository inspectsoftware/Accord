use serde::Deserialize;

#[derive(Deserialize, Debug)]
pub struct Me {
    pub id: String,
    pub display_name: Option<String>,
    pub product: Option<String>,
}
