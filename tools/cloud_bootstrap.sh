#!/usr/bin/env bash
# One-command bootstrap for running Audacity-RS headless verification & autonomous porting
# on an Ubuntu cloud VM (e.g. Hetzner / DigitalOcean / GCP / AWS) inside tmux — no awake laptop needed.
set -euo pipefail

REPO_URL="${1:-https://github.com/nthnluu/audacity-rust.git}"
WORKDIR="${HOME}/audacity-rust"

echo "==> Installing system dependencies (Docker, git, tmux)..."
sudo apt-get update
sudo apt-get install -y docker.io git tmux curl
sudo systemctl enable --now docker
sudo usermod -aG docker "$USER" || true

if [ ! -d "$WORKDIR" ]; then
    echo "==> Cloning $REPO_URL into $WORKDIR..."
    git clone "$REPO_URL" "$WORKDIR"
fi

cd "$WORKDIR"
echo "==> Fetching read-only Audacity 3.7.9 C++ reference sources..."
./tools/setup_reference.sh --source-only || ./tools/setup_reference.sh

echo "==> Building headless Audacity-RS oracle container..."
docker build -f docker/Dockerfile.oracle -t audacity-rs-lab .

echo ""
echo "Ready! Start a persistent tmux session that survives SSH disconnects:"
echo "  tmux new -s audacity-port"
echo "  docker run -it --rm -v \"$WORKDIR:/workspace\" audacity-rs-lab bash"
echo "  # Inside container:"
echo "  ./tools/harness.py status"
echo "  xvfb-run -a python3 oracle/e2e/real_audacity_oracle.py probe"
