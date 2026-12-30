# The website with its own web server, listening on port 80:
#
#   scripts/build-website.sh
#   docker build -f website/Dockerfile -t rastrum-website .
FROM caddy:2-alpine
COPY website/Caddyfile /etc/caddy/Caddyfile
COPY target/website/ /srv/
