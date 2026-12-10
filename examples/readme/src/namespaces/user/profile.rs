use es_fluent::{EsFluent, EsFluentLabel};

#[derive(EsFluent)]
#[fluent(namespace = "namespaces/user/profile")]
pub enum Gender {
    Male,
    Female,
    Other(String),
    Helicopter { type_: String },
}

#[derive(EsFluentLabel)]
#[fluent(namespace = "namespaces/user/profile")]
pub struct UserProfile;

#[derive(EsFluentLabel)]
#[fluent(namespace = "user")]
pub enum FolderStatus {
    Active,
    Inactive,
}

#[derive(EsFluentLabel)]
#[fluent(namespace = "namespaces/user")]
pub struct FolderUserProfile;
