FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
ARG TARGETARCH
COPY --chmod=0555 gdrive-s3-linux-${TARGETARCH} /usr/local/bin/gdrive-s3
WORKDIR /home/nonroot
ENV DATABASE_URL=sqlite:///home/nonroot/gdrive-s3.db
EXPOSE 9000 9001
ENTRYPOINT ["/usr/local/bin/gdrive-s3"]
