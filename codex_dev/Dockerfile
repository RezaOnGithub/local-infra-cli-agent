FROM node:current-trixie

RUN apt update && apt upgrade --yes \
    && apt install wget curl build-essential cmake rustup fish fd-find \
                ripgrep less ninja-build meson golang tree hx --yes \
    && apt clean && rm -rf /var/lib/apt/lists/*
ENV PATH="/root/go/bin:$PATH"
ENV PATH="/root/.local/bin:$PATH"
COPY --from=ghcr.io/astral-sh/uv:latest /uv /uvx /bin/

COPY <<'EOF' /usr/local/bin/setup-agent-runtime
#!/bin/sh
set -eu

export PATH="/root/go/bin:/root/.local/bin:$PATH"
export NPM_CONFIG_PREFIX="/root/.local"
mkdir -p /root/.local

if ! rustup default 2>/dev/null | grep -q '^stable'; then
    rustup default stable
fi

if ! command -v gopls >/dev/null 2>&1; then
    go install golang.org/x/tools/gopls@latest
fi

if ! command -v dlv >/dev/null 2>&1; then
    go install github.com/go-delve/delve/cmd/dlv@latest
fi

if ! command -v codex >/dev/null 2>&1; then
    npm install -g @openai/codex
fi

git config --global user.name "Assistant"
git config --global user.email "assistant@codex.local"
EOF

COPY <<'EOF' /usr/local/bin/docker-entrypoint.sh
#!/bin/sh
set -eu

/usr/local/bin/setup-agent-runtime
exec "$@"
EOF

RUN chmod 755 /usr/local/bin/setup-agent-runtime /usr/local/bin/docker-entrypoint.sh

WORKDIR /root/
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["sleep", "infinity"]
