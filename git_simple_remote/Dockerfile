FROM debian:latest

ARG USERNAME=git
ARG UID=10001
ARG GID=10001
ENV USERNAME="${USERNAME}"

RUN apt update && apt upgrade --yes && apt install --yes --no-install-recommends openssh-server ca-certificates git ripgrep fd-find \
	&& rm -rf /var/lib/apt/lists/* \
	&& groupadd --gid "${GID}" "${USERNAME}" \
	&& useradd \
		--uid "${UID}" \
		--gid "${GID}" \
		--create-home \
		--shell /bin/bash \
		"${USERNAME}" \
	&& mkdir -p /run/sshd \
	&& mkdir -p "/home/${USERNAME}/.ssh" \
	&& chmod 700 "/home/${USERNAME}/.ssh" \
	&& chown -R "${USERNAME}:${USERNAME}" "/home/${USERNAME}/.ssh"

COPY <<"EOT" /etc/ssh/sshd_config
Port 22
PubkeyAuthentication yes
AuthenticationMethods publickey
PasswordAuthentication no
PermitEmptyPasswords no
PermitRootLogin no
StrictModes yes
X11Forwarding no
PrintMotd no
EOT

COPY <<"EOT" /usr/local/bin/docker-entrypoint.sh
#!/bin/sh
set -eu
ssh-keygen -A
mkdir -p "/home/${USERNAME}/.ssh"
chown -R "${USERNAME}:${USERNAME}" "/home/${USERNAME}"
chmod 700 "/home/${USERNAME}/.ssh"
if [ -f "/home/${USERNAME}/.ssh/authorized_keys" ]; then
	chmod 600 "/home/${USERNAME}/.ssh/authorized_keys"
fi
exec "$@"
EOT

RUN usermod -p '*' git

RUN chmod 755 /usr/local/bin/docker-entrypoint.sh

EXPOSE 22
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
CMD ["/usr/sbin/sshd", "-D", "-e"]
