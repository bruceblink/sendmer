// Verify a real direct blob transfer, then reject a new transport connection
// after cancellation. Active CLI receive cancellation is covered separately.
#[tokio::test]
async fn send_handle_cancel_revokes_ticket_for_later_receives() {
    let source_dir = tempfile::tempdir().expect("source directory");
    let source_file = source_dir.path().join("revoked.bin");
    let expected_content = b"revoked ticket";
    tokio::fs::write(&source_file, expected_content)
        .await
        .expect("write source file");
    let result = sender::send(
        source_file,
        SendOptions {
            relay_mode: RelayModeOption::Disabled,
            ticket_type: AddrInfoOptions::Addresses,
            magic_ipv4_addr: Some("127.0.0.1:0".parse().expect("loopback bind address")),
            ..SendOptions::default()
        },
        None,
    )
    .await
    .expect("start sender");
    let ticket = result.ticket.clone();
    assert_direct_loopback_ticket(&ticket);

    let receive_endpoint = direct_loopback_endpoint().await;
    assert_ne!(receive_endpoint.id(), ticket.addr().id);
    verify_active_ticket(&receive_endpoint, &ticket, expected_content).await;

    let revoked_address = ticket.addr().clone();
    result.into_handle().cancel().await.expect("cancel sender");
    assert_new_connection_rejected(&receive_endpoint, revoked_address).await;
    receive_endpoint.close().await;
}

fn assert_direct_loopback_ticket(ticket: &iroh_blobs::ticket::BlobTicket) {
    assert_eq!(ticket.addr().relay_urls().count(), 0);
    assert!(
        ticket
            .addr()
            .ip_addrs()
            .any(|address| address.ip().is_loopback() && address.port() != 0),
        "direct ticket should contain a bound loopback address: {:?}",
        ticket.addr()
    );
}

async fn direct_loopback_endpoint() -> iroh::Endpoint {
    iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
        .relay_mode(iroh::RelayMode::Disabled)
        .bind_addr(
            "127.0.0.1:0"
                .parse::<std::net::SocketAddr>()
                .expect("loopback bind address"),
        )
        .expect("configure direct receiver endpoint")
        .bind()
        .await
        .expect("bind direct receiver endpoint")
}

async fn verify_active_ticket(
    endpoint: &iroh::Endpoint,
    ticket: &iroh_blobs::ticket::BlobTicket,
    expected_content: &[u8],
) {
    let connection = tokio::time::timeout(
        Duration::from_secs(10),
        endpoint.connect(ticket.addr().clone(), iroh_blobs::protocol::ALPN),
    )
    .await
    .expect("active ticket should connect within the direct-connect deadline")
    .expect("active direct ticket should accept a receiver");
    let store = iroh_blobs::store::mem::MemStore::new();
    store
        .remote()
        .fetch(connection.clone(), ticket.hash_and_format())
        .await
        .expect("active ticket should deliver the complete collection");
    connection.close(0_u32.into(), b"active ticket verified");
    drop(connection);

    let collection =
        iroh_blobs::format::collection::Collection::load(ticket.hash(), store.as_ref())
            .await
            .expect("read active ticket collection");
    assert_eq!(collection.len(), 1);
    let (name, hash) = collection.iter().next().expect("collection file entry");
    assert_eq!(name, "revoked.bin");
    let received_content = store
        .get_bytes(*hash)
        .await
        .expect("read active ticket payload");
    assert_eq!(received_content.as_ref(), expected_content);
    store.shutdown().await.expect("close active receiver store");
}

async fn assert_new_connection_rejected(endpoint: &iroh::Endpoint, address: iroh::EndpointAddr) {
    let connect = tokio::time::timeout(
        Duration::from_millis(100),
        endpoint.connect(address, iroh_blobs::protocol::ALPN),
    );
    match tokio::time::timeout(Duration::from_secs(2), connect)
        .await
        .expect("revoked connection check exceeded its outer deadline")
    {
        Err(_) | Ok(Err(_)) => {}
        Ok(Ok(connection)) => {
            connection.close(0_u32.into(), b"unexpected revoked connection");
            panic!("sender accepted the revoked ticket");
        }
    }
}
