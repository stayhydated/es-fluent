use es_fluent::FluentLabel as _;
use es_fluent_manager_embedded::{EmbeddedModules, ReadyEmbeddedI18n};
use example_shared_lib::Languages;
use readme::*;
use std::time::{Duration, UNIX_EPOCH};
use strum::IntoEnumIterator as _;

fn main() {
    let modules = EmbeddedModules::try_discover().expect("i18n modules should be valid");
    for locale in Languages::iter() {
        let i18n = modules
            .for_language(locale)
            .expect("locale should be supported");
        println!("=== Locale: {locale:?} ===");
        run(&i18n);
    }
}

fn run(i18n: &ReadyEmbeddedI18n) {
    println!("=== Deriving Messages ===");
    println!(
        "InvalidPassword: {}",
        i18n.localize_message(&LoginError::InvalidPassword)
    );
    println!(
        "UserNotFound: {}",
        i18n.localize_message(&LoginError::UserNotFound {
            username: "john".to_string()
        })
    );
    println!(
        "Something: {}",
        i18n.localize_message(&LoginError::Something(
            "a".to_string(),
            "b".to_string(),
            "c".to_string(),
        ))
    );

    let welcome = WelcomeMessage {
        name: "John",
        count: 5,
    };
    println!("WelcomeMessage: {}", i18n.localize_message(&welcome));
    let event = EventStartsAt {
        starts_at: UNIX_EPOCH + Duration::from_secs(1_784_035_815),
    };
    println!("EventStartsAt: {}", i18n.localize_message(&event));
    let operation = OperationElapsed {
        elapsed: Duration::from_secs(3_723),
    };
    println!("OperationElapsed: {}", i18n.localize_message(&operation));
    println!(
        "TransactionError Network: {}",
        i18n.localize_message(&TransactionError::Network(NetworkError::ApiUnavailable))
    );

    println!("\n=== Using Choices ===");
    let greeting = Greeting {
        name: "John",
        gender: Some(&GenderChoice::Male),
    };
    println!("Greeting: {}", i18n.localize_message(&greeting));

    println!("\n=== Generating Variants ===");
    println!(
        "LoginFormVariants Username Label: {}",
        i18n.localize_message(&LoginFormVariantsLabelVariants::Username)
    );
    println!(
        "ActiveFormField: {}",
        i18n.localize_message(&ActiveFormField {
            field: LoginFormVariantsLabelVariants::Username,
        })
    );
    println!(
        "SettingsTab Notifications: {}",
        i18n.localize_message(&SettingsTabVariants::Notifications)
    );

    println!("\n=== Type-level Labels ===");
    println!("GenderLabelOnly: {}", GenderLabelOnly::localize_label(i18n));
    println!(
        "GenderLabelOnly maybe: {:?}",
        GenderLabelOnly::try_localize_label(i18n)
    );
    println!(
        "LoginFormCombined Description: {}",
        LoginFormCombinedDescriptionVariants::localize_label(i18n)
    );
}
