use aic_agent::{ApprovalDecision, ApprovalMode, ApprovalRequest, ApprovalRisk};
use aic_server::ApprovalGate;

fn sample_request(risk: ApprovalRisk, pattern: &str) -> ApprovalRequest {
    ApprovalRequest {
        project: "proj".to_string(),
        card: "worker-a".to_string(),
        action: "run shell command".to_string(),
        pattern: pattern.to_string(),
        risk,
        preview: Some("cargo test".to_string()),
    }
}

#[tokio::test]
async fn auto_mode_allows_everything_immediately() {
    let gate = ApprovalGate::new(ApprovalMode::Auto);
    assert_eq!(
        gate.request(sample_request(ApprovalRisk::High, "bash"))
            .await,
        ApprovalDecision::Allow
    );
    assert!(gate.list_pending().is_empty());
}

#[tokio::test]
async fn assisted_mode_allows_low_risk_and_queues_high_risk() {
    let gate = ApprovalGate::new(ApprovalMode::Assisted);
    assert_eq!(
        gate.request(sample_request(ApprovalRisk::Low, "read"))
            .await,
        ApprovalDecision::Allow
    );

    let (id, rx) = gate.enqueue(sample_request(ApprovalRisk::High, "bash:cargo"));
    assert_eq!(gate.list_pending().len(), 1);
    assert!(gate.decide(id, ApprovalDecision::AllowSimilar).is_some());
    assert_eq!(rx.await.unwrap(), ApprovalDecision::AllowSimilar);

    // Matching pattern is now auto-allowed for this session.
    assert_eq!(
        gate.request(sample_request(ApprovalRisk::High, "bash:cargo"))
            .await,
        ApprovalDecision::Allow
    );
}

#[tokio::test]
async fn manual_mode_queues_low_risk_and_cancel_for_card_rejects() {
    let gate = ApprovalGate::new(ApprovalMode::Manual);
    let gate_clone = gate.clone();
    let handle = tokio::spawn(async move {
        gate_clone
            .request(sample_request(ApprovalRisk::Low, "read"))
            .await
    });

    // Wait briefly for the request to enter the queue.
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert_eq!(gate.list_pending().len(), 1);
    assert_eq!(gate.cancel_for_card("proj", "worker-a"), 1);
    assert_eq!(
        handle.await.unwrap(),
        ApprovalDecision::Reject {
            reason: Some("card stopped or reset".to_string()),
        }
    );
    assert!(gate.list_pending().is_empty());
}
