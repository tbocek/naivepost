//! §2 S5's live half, shared: one dial that honours a server's refusal of the `tools` field.

use crate::llm_tools_offer;
use crate::tool_loop;
use crate::tools::Tool;

pub type BodyBuilder<'a> = &'a dyn Fn(Option<&[Tool]>) -> Result<String, String>;

pub type Dialer<'a, S> = &'a dyn Fn(&str) -> Result<S, String>;

/// A non-stop error on the first round naming the `tools` field sends the request again without it, said once (§2).
pub fn dial_honouring_refusal<S>(
    step: &str,
    server: &str,
    offered: Option<&[Tool]>,
    build: BodyBuilder<'_>,
    dial: Dialer<'_, S>,
    log: &dyn Fn(&str),
) -> Result<S, String> {
    let offer = offered.and_then(|tools| llm_tools_offer::tools_for(server, tools));
    let body = build(offer.as_deref())?;
    match dial(&body) {
        Ok(sent) => Ok(sent),
        Err(why) => {
            if !llm_tools_offer::honour_refusal(server, &why, 1) {
                return Err(why);
            }
            log(&tool_loop::refused_log(step, &why));
            let bare = build(None)?;
            dial(&bare)
        }
    }
}

/// A tool loop's failed round: whether it is asked again without the `tools` field. Only the first round and only
/// when the field was sent; the refusal is said once through `log` and remembered for this server (§2 S5).
pub fn resend_bare(
    step: &str,
    server: &str,
    offered: bool,
    round: u32,
    why: &str,
    log: &dyn Fn(&str),
) -> bool {
    if !(offered && round == 1 && llm_tools_offer::honour_refusal(server, why, 1)) {
        return false;
    }
    log(&tool_loop::refused_log(step, why));
    true
}

/// A dial that brought no good answer, in its two wordings.
pub struct Failed {
    /// What the refusal rule reads: the wire's own words, or the status with the server's message beside it (a bare
    /// 400 cannot tell whether the `tools` field was refused).
    pub why: String,
    /// This call's error: the step and model named before the reason.
    pub told: String,
}

/// A dial's answer when it is a good one; a transport error and a non-2xx status come back as [`Failed`].
pub fn answered(
    step: &str,
    model: &str,
    url: &str,
    answer: Result<crate::server_leg::Sent, String>,
) -> Result<crate::server_leg::Sent, Failed> {
    match answer {
        Ok(sent) if sent.ok() => Ok(sent),
        Ok(sent) => {
            let why = format!(
                "{step} call to {model} at {url} answered {}: {}",
                sent.status,
                sent.body.trim()
            );
            Err(Failed {
                told: why.clone(),
                why,
            })
        }
        Err(why) => Err(Failed {
            told: format!("{step} call to {model}: {why}"),
            why,
        }),
    }
}
