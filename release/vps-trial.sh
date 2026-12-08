#!/usr/bin/env bash
# The "VPS in 10 minutes" trial: runs docs/guides/self-host-vps.md on a blank server and times each step.
# Usage: release/vps-trial.sh <root@host> [--user NAME]
# The server is a fresh Debian or Ubuntu with systemd and SSH access as root. The steps that need a human
# (logins, Tailscale approval) pause and say what to do; everything else runs unattended.
# The result is a table of steps and seconds, and the verdict: all steps passed, total under 600 s of
# machine time (human pauses are not counted).
set -euo pipefail

target=${1:?usage: release/vps-trial.sh <root@host> [--user NAME]}
shift
user=dev
while (($#)); do
  case $1 in
    --user) user=$2; shift 2 ;;
    *) printf 'vps-trial.sh: unknown option %s\n' "$1" >&2; exit 2 ;;
  esac
done
host=${target#*@}
ssh_opts=(-o StrictHostKeyChecking=accept-new -o ServerAliveInterval=15)
results=()
machine_seconds=0
failed=0

root() { ssh "${ssh_opts[@]}" "$target" "$@"; }
# A fresh SSH login as the user: the installer needs the systemd user session it creates.
as_user() { ssh "${ssh_opts[@]}" "$user@$host" "$@"; }

step() { # name command... (timed, counted in the machine time)
  local name=$1 began=$SECONDS status=ok
  shift
  printf '\n==> %s\n' "$name" >&2
  "$@" || status=FAILED
  local took=$((SECONDS - began))
  machine_seconds=$((machine_seconds + took))
  results+=("$(printf '%-44s %5ss  %s' "$name" "$took" "$status")")
  [[ $status == ok ]] || failed=1
}

pause() { # what the human does
  printf '\n--- Your turn (not timed): %s\n    Press Enter when done. ' "$1" >&2
  read -r _
}

create_user() {
  root "id $user >/dev/null 2>&1 || adduser --disabled-password --gecos '' $user"
  root "usermod -aG sudo $user && echo '$user ALL=(ALL) NOPASSWD:ALL' >/etc/sudoers.d/90-$user"
  root "rsync --archive --chown=$user:$user ~/.ssh /home/$user || { mkdir -p /home/$user/.ssh && cp ~/.ssh/authorized_keys /home/$user/.ssh/ && chown -R $user:$user /home/$user/.ssh; }"
  as_user true
}

prerequisites() {
  as_user "sudo apt-get update -qq && sudo apt-get install -y -qq curl git bubblewrap"
}

install() {
  as_user "curl -fsSL https://raw.githubusercontent.com/tomorrow-dev/tomorrow-code/main/release/install.sh | sh"
  as_user "PATH=\$HOME/.local/bin:\$PATH tmrw daemon status"
}

linger() {
  as_user "loginctl show-user $user --property=Linger | grep -q 'Linger=yes' || sudo loginctl enable-linger $user"
  as_user "loginctl show-user $user --property=Linger | grep -q 'Linger=yes'"
}

tailscale_install() {
  as_user "command -v tailscale >/dev/null || curl -fsSL https://tailscale.com/install.sh | sh"
}

serve() {
  as_user "sudo tailscale set --operator=$user && PATH=\$HOME/.local/bin:\$PATH tmrw daemon install --serve"
  as_user "PATH=\$HOME/.local/bin:\$PATH tmrw web pair" | tee /dev/stderr | grep -q 'ts.net'
}

hardening() {
  as_user "sudo apt-get install -y -qq ufw && sudo ufw allow OpenSSH && sudo ufw --force enable"
  as_user "sudo ss -ltnp" >&2
}

doctor() {
  as_user "PATH=\$HOME/.local/bin:\$PATH tmrw doctor"
}

step "create the user, copy the SSH key" create_user
step "install bubblewrap, git, curl" prerequisites
step "install Tomorrow Code" install
step "lingering on" linger
step "install Tailscale" tailscale_install
pause "on the server run 'sudo tailscale up' (as $user over SSH) and open the printed URL to add it to your tailnet."
step "serve the web client over Tailscale" serve
pause "run 'tmrw login' on the server and paste the code (Claude), then pair your phone from the QR of 'tmrw web pair'."
step "close inbound ports except SSH" hardening
step "tmrw doctor exits 0" doctor

printf '\n%s\n' "Step                                          Time   Result"
printf '%s\n' "${results[@]}"
printf 'Machine time: %ss (target: under 600s)\n' "$machine_seconds"
if ((failed)); then
  printf 'Verdict: FAILED, fix the guide or the installer at the step marked FAILED.\n'
  exit 1
fi
((machine_seconds < 600)) || { printf 'Verdict: slower than 10 minutes.\n'; exit 1; }
printf 'Verdict: the guide holds on a blank server.\n'
