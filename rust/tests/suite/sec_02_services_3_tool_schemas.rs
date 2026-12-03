//! §02-services §3, the tool catalogue: each tool is offered with its arguments as a JSON schema, since llama.cpp
//! builds the reply grammar from the offer and a tool offered by name alone comes back with `{}`.

use naivepost::exchanges::{Message, Mode, Part};
use naivepost::roles::Job;
use naivepost::tools::Tool;

#[test]
fn sec_02_services_3_every_tool_is_offered_with_its_arguments() {
    let jobs = [
        Job::Describe,
        Job::Retakes,
        Job::ModelCut,
        Job::ClipRules,
        Job::Narrate,
        Job::UploadText,
        Job::Subtitles,
    ];
    let offered = jobs
        .iter()
        .flat_map(|job| naivepost::tools::offered(*job))
        .chain(naivepost::tools::policy_tools())
        .chain(naivepost::tools::text_gate_tools());
    for tool in offered {
        let schema = tool.parameters();
        assert_eq!(
            schema["type"],
            "object",
            "{}: an object of arguments",
            tool.name()
        );
        let properties = schema["properties"].as_object().expect("properties");
        for required in schema["required"].as_array().expect("a required list") {
            let name = required.as_str().expect("a name");
            assert!(
                properties.contains_key(name),
                "{}: `{name}` is required and declared",
                tool.name()
            );
        }
    }
    // §3's tables, spot-checked: the arguments the executors read by these names.
    let props = |tool: Tool| -> Vec<String> {
        tool.parameters()["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect()
    };
    assert_eq!(props(Tool::DescribeFrames), ["events", "state"]);
    assert_eq!(props(Tool::FixLine), ["n", "text"]);
    assert_eq!(props(Tool::SetPolicy), ["because", "field", "value"]);
    assert_eq!(
        props(Tool::WriteLine),
        ["at", "clip", "emotion", "pos", "text"]
    );
    assert_eq!(props(Tool::JudgeText), ["changed", "what"]);
    assert_eq!(props(Tool::NameSpeakers), ["people"]);

    let messages = vec![Message {
        role: "user".to_string(),
        parts: vec![Part::Text("hello".to_string())],
    }];
    let body = naivepost::llm_request::body(
        "describe",
        "a-model",
        &messages,
        Mode::Execute,
        Some(&[Tool::DescribeFrames, Tool::Finish]),
        true,
    )
    .expect("a body");
    let offered = body["tools"].as_array().expect("tools offered");
    assert_eq!(offered[0]["function"]["name"], "describe_frames");
    assert_eq!(
        offered[0]["function"]["parameters"]["properties"]["events"]["items"]["properties"]
            ["frame"]["type"],
        "integer",
        "the offer carries the schema: {body}"
    );
}
