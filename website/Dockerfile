# The website with its own web server, listening on port 80:
#
#   scripts/build-website.sh
#   docker build -f website/Dockerfile -t rastrum-website .
FROM caddy:2-alpine
# In place of Caddy's own: GitHub refuses an image that says it comes from a
# repository that the workflow may not write to.
LABEL org.opencontainers.image.source="https://github.com/fenneltheloon/rastrum" \
      org.opencontainers.image.url="https://rastrum-engraver.org" \
      org.opencontainers.image.documentation="https://docs.rastrum-engraver.org/design/website.html" \
      org.opencontainers.image.title="The Rastrum website" \
      org.opencontainers.image.description="rastrum-engraver.org, its documentation and its playground, with a web server" \
      org.opencontainers.image.vendor="Rastrum" \
      org.opencontainers.image.version="latest"
COPY website/Caddyfile /etc/caddy/Caddyfile
COPY target/website/ /srv/
