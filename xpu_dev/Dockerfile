FROM intel/intel-extension-for-pytorch:2.8.10-xpu-pip-jupyter

RUN apt update && apt upgrade --yes
RUN apt install curl build-essential cmake fish fd-find ripgrep less ninja-build meson bash openssh-client --yes
#ADD --chmod=+x https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init /usr/bin/rustup-init
#RUN rustup-init -y
RUN pip install pydantic sympy polars[pydantic]
