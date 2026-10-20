//! Uses the same staged PR reader after validating the requested destination.
use super::*;
pub(crate) fn read_destination<T: Api>(
    github: &GitHub<T>,
    target: Target,
    web_host: &str,
    mut deliver: impl FnMut(Result<Response, String>),
) {
    if let Some(number) = target.pr {
        let header = github.read_header(number).and_then(|header| {
            let pr = &header.pr;
            let identity = url::Url::parse(&pr.summary.url)?;
            let parts: Vec<_> = identity.path_segments().into_iter().flatten().collect();
            ensure!(
                pr.summary.number == number
                    && identity.scheme() == "https"
                    && identity
                        .host_str()
                        .is_some_and(|host| host.eq_ignore_ascii_case(web_host))
                    && identity.port().is_none()
                    && identity.username().is_empty()
                    && identity.password().is_none()
                    && identity.query().is_none()
                    && identity.fragment().is_none()
                    && parts.len() == 4
                    && parts[0].eq_ignore_ascii_case(target.repo.owner())
                    && parts[1].eq_ignore_ascii_case(target.repo.name())
                    && parts[2] == "pull"
                    && parts[3].parse::<u64>().ok() == Some(number),
                "PR destination identity mismatch"
            );
            Ok(header)
        });
        let header = match header {
            Ok(header) => header,
            Err(e) => {
                deliver(Err(format!("{e:#}")));
                return;
            }
        };
        read_pr(github, number, Some(header), |result| {
            let result = result.map(|response| match response {
                Response::Header(pr) => Response::Navigated {
                    target: target.clone(),
                    opened: ght::navigation::Opened::Pr(Box::new(pr)),
                },
                other => other,
            });
            deliver(result);
        });
    } else {
        let result = if let Some(actions) = target.actions {
            github
                .ci_entry(actions)
                .map(|(run, job)| ght::navigation::Opened::Actions(Box::new(run), job))
        } else {
            github
                .list_pull_requests()
                .map(ght::navigation::Opened::List)
        };
        deliver(
            result
                .map(|opened| Response::Navigated { target, opened })
                .map_err(|e| format!("{e:#}")),
        );
    }
}

#[cfg(test)]
#[path = "../tests/unit/destination_read.rs"]
mod tests;
