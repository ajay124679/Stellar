# Security policy

Stellar runs next to a logged-in Steam session, so security reports are welcome and taken
seriously.

**Please report vulnerabilities privately** through GitHub's "Report a vulnerability"
(Security → Advisories) on this repository, not in public issues.

Things that are in scope:

* a way for a web page or another local user to drive Stellar's local API;
* a plugin escaping its declared permissions in a way the docs don't already describe
  (see `docs/PLUGINS.md` § "What isolation does not do");
* Stellar connecting to anything other than a verified, loopback Steam endpoint;
* Stellar writing to Steam's install directory, or touching the in-game overlay.

Known and documented limits, which are *not* vulnerabilities: anyone on the machine can
use CEF's remote debugging port once Steam enables it, and plugins with `dom-write` share
the page's DOM.
