//! Engine-swap contract suite for `aic_agent`.
//!
//! When replacing Pi with another engine, implement `Engine` and `Agent` and
//! pass it to `verify_engine_contract` to see immediately what matches or breaks.

use std::time::Duration;

use aic_agent::{
    Agent, AgentError, AgentEvent, AgentSpec, ApprovalDecision, ApprovalMode, ApprovalRequest,
    ApprovalRisk, Engine, ModelInfo,
};
use async_trait::async_trait;
use tokio::sync::mpsc::{self, UnboundedReceiver};

struct StubAgent {
    events: mpsc::UnboundedSender<AgentEvent>,
}

#[async_trait]
impl Agent for StubAgent {
    async fn send(&self, text: &str) -> Result<(), AgentError> {
        let _ = self.events.send(AgentEvent::RunStarted);
        let _ = self.events.send(AgentEvent::UserMessage {
            text: text.to_string(),
        });
        let _ = self.events.send(AgentEvent::AssistantMessage {
            text: format!("echo: {text}"),
        });
        let _ = self.events.send(AgentEvent::Usage {
            input_tokens: 10,
            output_tokens: 5,
            cost: 0.0,
        });
        let _ = self.events.send(AgentEvent::RunSettled { aborted: false });
        Ok(())
    }

    async fn abort(&self) -> Result<(), AgentError> {
        let _ = self.events.send(AgentEvent::RunSettled { aborted: true });
        Ok(())
    }

    async fn models(&self) -> Result<Vec<ModelInfo>, AgentError> {
        Ok(vec![ModelInfo {
            provider: "stub".to_string(),
            id: "stub-1".to_string(),
            name: "Stub 1".to_string(),
        }])
    }

    async fn set_model(&self, _provider: &str, _id: &str) -> Result<(), AgentError> {
        Ok(())
    }

    async fn set_thinking(&self, _level: &str) -> Result<(), AgentError> {
        Ok(())
    }

    async fn stop(self: Box<Self>, _grace: Duration) -> Option<i32> {
        let _ = self.events.send(AgentEvent::Exited {
            code: Some(0),
            detail: String::new(),
        });
        Some(0)
    }
}

struct StubEngine;

#[async_trait]
impl Engine for StubEngine {
    fn name(&self) -> &'static str {
        "stub"
    }

    async fn start(
        &self,
        _spec: AgentSpec,
    ) -> Result<(Box<dyn Agent>, UnboundedReceiver<AgentEvent>), AgentError> {
        let (tx, rx) = mpsc::unbounded_channel();
        Ok((Box::new(StubAgent { events: tx }), rx))
    }
}

async fn verify_engine_contract(engine: &dyn Engine) {
    assert!(!engine.name().is_empty());
    let (agent, mut events) = engine
        .start(AgentSpec::default())
        .await
        .expect("engine should start");

    let models = agent.models().await.expect("models should succeed");
    assert!(!models.is_empty());
    agent
        .set_model(&models[0].provider, &models[0].id)
        .await
        .expect("set_model should succeed");
    agent
        .set_thinking("low")
        .await
        .expect("set_thinking should succeed");

    agent.send("ping").await.expect("send should succeed");
    let mut saw_started = false;
    let mut saw_reply = false;
    let mut saw_settled = false;
    while let Ok(event) = events.try_recv() {
        match event {
            AgentEvent::RunStarted => saw_started = true,
            AgentEvent::AssistantMessage { text } => saw_reply = text.contains("ping"),
            AgentEvent::RunSettled { aborted: false } => saw_settled = true,
            _ => {}
        }
    }
    assert!(saw_started, "expected RunStarted");
    assert!(saw_reply, "expected AssistantMessage");
    assert!(saw_settled, "expected RunSettled");

    agent.abort().await.expect("abort should succeed");
    assert!(matches!(
        events.try_recv(),
        Ok(AgentEvent::RunSettled { aborted: true })
    ));

    let code = agent.stop(Duration::from_secs(2)).await;
    assert_eq!(code, Some(0));
    assert!(matches!(
        events.try_recv(),
        Ok(AgentEvent::Exited { code: Some(0), .. })
    ));
}

fn block_on_ready<F: std::future::Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, RawWaker, RawWakerVTable, Waker};
    fn clone(data: *const ()) -> RawWaker {
        RawWaker::new(data, &VTABLE)
    }
    fn noop(_: *const ()) {}
    static VTABLE: RawWakerVTable = RawWakerVTable::new(clone, noop, noop, noop);
    let waker = unsafe { Waker::from_raw(RawWaker::new(std::ptr::null(), &VTABLE)) };
    let mut cx = Context::from_waker(&waker);
    let mut fut = std::pin::pin!(fut);
    match fut.as_mut().poll(&mut cx) {
        Poll::Ready(val) => val,
        Poll::Pending => panic!("stub contract future unexpectedly yielded Pending"),
    }
}

#[test]
fn stub_engine_satisfies_contract() {
    block_on_ready(verify_engine_contract(&StubEngine));
}

#[test]
fn approval_types_round_trip_json() {
    assert_eq!(ApprovalMode::default(), ApprovalMode::Assisted);
    let req = ApprovalRequest {
        project: "grid".to_string(),
        card: "worker-a".to_string(),
        action: "run shell".to_string(),
        pattern: "bash".to_string(),
        risk: ApprovalRisk::High,
        preview: Some("cargo test".to_string()),
    };
    let json = serde_json::to_string(&req).unwrap();
    let decoded: ApprovalRequest = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, req);

    let decision = ApprovalDecision::Reject {
        reason: Some("unsafe".to_string()),
    };
    let decision_json = serde_json::to_string(&decision).unwrap();
    let decoded_decision: ApprovalDecision = serde_json::from_str(&decision_json).unwrap();
    assert_eq!(decoded_decision, decision);
}
