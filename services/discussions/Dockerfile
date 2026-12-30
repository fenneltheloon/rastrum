# The bot that copies between GitHub Discussions and Discord. It keeps what it
# has copied in /data.
#
#   docker build -t rastrum-discussions services/discussions
FROM python:3.13-slim
WORKDIR /bot
COPY requirements.txt .
RUN pip install --no-cache-dir -r requirements.txt
COPY *.py ./
VOLUME /data
CMD ["python", "main.py"]
