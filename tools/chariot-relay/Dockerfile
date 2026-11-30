FROM python:3.13-slim
WORKDIR /srv/relay
COPY relay.py .
USER 65532:65532
ENTRYPOINT ["python3", "-B", "relay.py", "--host", "0.0.0.0"]
