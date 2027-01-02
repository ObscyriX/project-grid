use aic_coord::{QuestionBlock, QuestionItem};

pub(crate) fn join_items(blocks: &[QuestionBlock]) -> Vec<QuestionItem> {
    let mut items = Vec::new();
    for block in blocks {
        for item in &block.items {
            items.push(QuestionItem {
                number: (items.len() + 1) as u32,
                question: item.question.clone(),
                options: item.options.clone(),
                recommended: item.recommended.clone(),
            });
        }
    }
    items
}

pub(crate) fn question_resume_message(
    items: &[aic_tasks::QuestionItem],
    answers: &[aic_tasks::QuestionAnswer],
) -> String {
    let mut text = String::from("The human answered these questions:\n");
    for item in items {
        if let Some(answer) = answers.iter().find(|answer| answer.number == item.number) {
            text.push_str(&format!("{}: {}\n", item.question, answer.text));
        }
    }
    text
}
