FROM debian:12-slim@sha256:e67eeead736ff7bbe258ef088bff683635c561b1fcfefad0806c1df4ab49ce0e
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates libgcc-s1 \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --uid 65532 --user-group --create-home --shell /bin/sh nonroot
ARG TARGETARCH
COPY --chmod=0555 gdrive-s3-linux-${TARGETARCH} /usr/local/bin/gdrive-s3
USER 65532:65532
WORKDIR /home/nonroot
ENV HOME=/home/nonroot
ENV DATABASE_URL=sqlite:///home/nonroot/gdrive-s3.db
EXPOSE 9000 9001
ENTRYPOINT ["/usr/local/bin/gdrive-s3"]
