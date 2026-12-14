# Reporting security issues

Use [GitHub private vulnerability reporting](https://github.com/Dist6/portrove/security/advisories/new). Include the affected version, expected behavior and steps to reproduce with a disposable project. Never attach a real profile, token, environment file or private log to a public issue.

Portrove executes trusted project commands under the current Windows account. Review scripts and dependencies before starting them. A Windows Job Object groups processes for cleanup and does not sandbox the project. Do not expose the control server through a network proxy. Review the permissions of any assistant you connect.

Only the latest source tree is maintained at present. There is no signed update channel yet.
