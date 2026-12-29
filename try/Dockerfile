# The safer way to try this branch: nothing of your computer is in it but this checkout.
#   docker build -t iii-try -f try/Dockerfile .
#   docker run --rm -it -p 127.0.0.1:18113:18113 -v iii-try:/iii/.try iii-try
# Ctrl+C stops it. The volume keeps the build and the chats; `docker volume rm iii-try` deletes them.
FROM node:22-bookworm@sha256:9e8b1147e80ab337b0f2f41bfac690fea276ca07260da6131096cee403152d63 AS node
FROM rust:1.97.1-bookworm@sha256:0e2bcaef56d041a486784e54104a81aebe0da44bd03019bd70bc0401e42e4a97
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/corepack/dist/corepack.js /usr/local/bin/corepack \
  && useradd --create-home try && mkdir -p /iii/.try && chown try:try /iii /iii/.try
COPY --chown=try:try . /iii
USER try
WORKDIR /iii
ENV TRY_CONTAINER=1
CMD ["bash", "-c", "trap 'try/start.sh stop; exit 0' INT TERM; try/start.sh && { tail -f .try/compose.log & wait; }"]
