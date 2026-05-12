FROM intel/intel-extension-for-pytorch:2.8.10-xpu

RUN apt update \
    && apt install git curl nano --yes \
    && git clone https://github.com/Comfy-Org/ComfyUI.git \
    && cd ComfyUI && pip install -r requirements.txt

WORKDIR /ComfyUI/
ENTRYPOINT [ "sleep", "infinity"]
#ENTRYPOINT ["python", "main.py", "--log-stdout", "--listen", "--base-directory", "/BASE", "--cache-none", "--reserve-vram", "2", "--use-pytorch-cross-attention"]
