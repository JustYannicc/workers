# The safer way to try this branch: nothing of your computer is in it but this checkout.
#   docker build -t iii-try -f try/Dockerfile .
#   docker run --rm -it -p 127.0.0.1:18113:18113 -v iii-try:/iii/.try iii-try
# Ctrl+C stops it. The volume keeps the build and the chats; `docker volume rm iii-try` deletes them.
FROM node:22-trixie@sha256:797b650165d4bcb42a5b09cf1322cd75269a46d9aa4c7dcfae4442f30b0380ea AS node
FROM rust:1.97.1-trixie@sha256:b1b3c9c0d921d7fa0a6d1f9ec7e4eab87f8c8ec97644c3d791450f131dec813f
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/corepack/dist/corepack.js /usr/local/bin/corepack \
  && useradd --create-home try && mkdir -p /iii/.try && chown try:try /iii /iii/.try
COPY --chown=try:try . /iii
USER try
WORKDIR /iii
ENV TRY_CONTAINER=1
CMD ["bash", "-c", "trap 'try/start.sh stop; exit 0' INT TERM; try/start.sh && { tail -f .try/compose.log & wait; }"]
