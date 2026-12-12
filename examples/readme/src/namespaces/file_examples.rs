use es_fluent::{EsFluent, EsFluentLabel, EsFluentVariants};

#[derive(EsFluent)]
#[fluent(namespace = "file_examples")]
pub struct Dialog {
    pub title: String,
}

#[derive(EsFluentLabel)]
#[fluent(namespace = "file_examples")]
pub enum Status {
    Active,
    Inactive,
}

#[derive(EsFluentVariants)]
#[fluent(namespace = "file_examples")]
pub enum StatusVariants {
    Active,
    Inactive,
}
