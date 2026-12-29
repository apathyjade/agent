#[test]
fn client_and_core_default_dirs_match() {
    assert_eq!(
        agent_client::daemon::default_data_dir(),
        agent_core::paths::default_data_dir()
    );
    assert_eq!(
        agent_client::daemon::default_config_dir(),
        agent_core::paths::default_config_dir()
    );
}
