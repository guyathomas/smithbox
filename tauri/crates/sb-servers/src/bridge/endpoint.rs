//! Where Smithbox's MCP server is, from the command line.

use hyper::Uri;

const DEFAULT_PORT: u16 = 22730;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoint {
    /// As messages show it.
    pub url: String,
    /// A name or an address, without the brackets around one of IPv6.
    pub host: String,
    pub port: u16,
    /// For the header `Host`.
    pub authority: String,
    pub path: String,
}

impl Endpoint {
    pub fn parse(arguments: &[String]) -> Result<Self, String> {
        let mut url = format!("http://127.0.0.1:{DEFAULT_PORT}/mcp");
        let mut has_url = false;
        let mut arguments = arguments.iter();
        while let Some(name) = arguments.next() {
            match (name.as_str(), arguments.next()) {
                ("--port", Some(text)) => {
                    let port = text.trim().parse::<u16>().ok().filter(|port| *port > 0);
                    let port = port.ok_or_else(|| format!("Invalid port '{text}'."))?;
                    if !has_url {
                        url = format!("http://127.0.0.1:{port}/mcp");
                    }
                }
                ("--url", Some(text)) => (url, has_url) = (text.clone(), true),
                _ => return Err(format!("Unknown argument '{name}'.")),
            }
        }
        Self::of(url)
    }

    fn of(url: String) -> Result<Self, String> {
        let uri = url.trim().parse::<Uri>();
        let Some((uri, authority)) = uri.ok().and_then(|uri| Some((uri.clone(), uri.authority()?.clone()))) else {
            return Err(format!("Invalid URL '{url}'."));
        };
        match uri.scheme_str() {
            Some("http") => {}
            // Smithbox only listens on this computer, where nothing has to be encrypted
            Some("https") => {
                return Err(format!("Smithbox doesn't answer https: use '{}'.", url.replacen("https", "http", 1)))
            }
            _ => return Err(format!("Invalid URL '{url}'.")),
        }
        Ok(Self {
            host: authority.host().trim_matches(['[', ']']).to_owned(),
            port: authority.port_u16().unwrap_or(80),
            path: uri.path_and_query().map_or("/", |path| path.as_str()).to_owned(),
            authority: authority.as_str().to_owned(),
            url,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> Result<Endpoint, String> {
        Endpoint::parse(&line.split_whitespace().map(str::to_owned).collect::<Vec<_>>())
    }

    #[test]
    fn the_command_line() {
        let endpoint = |line: &str| {
            let found = parse(line).unwrap();
            (found.url, found.host, found.port, found.path)
        };
        let expected =
            |url: &str, host: &str, port, path: &str| (url.to_owned(), host.to_owned(), port, path.to_owned());
        let default = expected("http://127.0.0.1:22730/mcp", "127.0.0.1", 22730, "/mcp");
        assert_eq!(endpoint(""), default);
        assert_eq!(endpoint("--port 5"), expected("http://127.0.0.1:5/mcp", "127.0.0.1", 5, "/mcp"));
        // The address counts more, as in the C# program
        let other = expected("http://[::1]:7/a?b=c", "::1", 7, "/a?b=c");
        assert_eq!(endpoint("--url http://[::1]:7/a?b=c --port 5"), other);
        assert_eq!(endpoint("--url http://localhost"), expected("http://localhost", "localhost", 80, "/"));
        for (line, message) in [
            ("--port", "Unknown argument '--port'."),
            ("--port 0", "Invalid port '0'."),
            ("--port 65536", "Invalid port '65536'."),
            ("--port x", "Invalid port 'x'."),
            ("--Port 5", "Unknown argument '--Port'."),
            ("--url", "Unknown argument '--url'."),
            ("--url mcp", "Invalid URL 'mcp'."),
            ("--url /mcp", "Invalid URL '/mcp'."),
            ("--url ftp://localhost/mcp", "Invalid URL 'ftp://localhost/mcp'."),
            ("--url https://localhost:5/mcp", "Smithbox doesn't answer https: use 'http://localhost:5/mcp'."),
        ] {
            assert_eq!(parse(line).unwrap_err(), message);
        }
    }
}
