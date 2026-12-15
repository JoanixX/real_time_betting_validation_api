use betting_validation_api::config::get_configuration;
use betting_validation_api::telemetry::{get_subscriber, init_subscriber};
use betting_validation_api::Application;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let file_appender = tracing_appender::rolling::never(".", "test_logs.txt");
    let (non_blocking, _guard) = tracing_appender::non_blocking(file_appender);

    use tracing_subscriber::fmt::writer::MakeWriterExt;
    let subscriber = get_subscriber(
        "betting_validation_api".into(),
        "info".into(),
        std::io::stdout.and(non_blocking),
    );
    init_subscriber(subscriber);

    let configuration = get_configuration().expect("Failed to load configuration");

    let application = Application::build(configuration).await?;

    tracing::info!("Starting the application on port {}", application.port());
    application.run_until_stopped().await?;

    Ok(())
}
