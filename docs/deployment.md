# Deployment

The Helm chart in [`deploy/charts/acheron`](../deploy/charts/acheron) follows the shared Kronos
layout ([KronosUI/docs/platform/delivery.md](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/delivery.md)).
Different in Acheron:

- **One replica, strategy `Recreate`.** Playback sessions live in the process. An update interrupts
  running playback for a few seconds.
- **`cache`**: volume at `/cache` for the segments of running sessions, an `emptyDir` with a size
  limit or a claim.
- **`library.mounts`**: media folders, always read only.
- **The server image contains ffmpeg and ffprobe**, copied as static binaries from
  `mwader/static-ffmpeg`, pinned by digest. The base stays distroless without a shell. For a new
  version change the digest in the `Dockerfile`.

```bash
kubectl create namespace acheron
kubectl -n acheron create secret generic acheron-secrets \
  --from-literal=ACHERON_AUTH__SESSION__SECRET="$(openssl rand -base64 48)" \
  --from-literal=ACHERON_AUTH__OIDC__CLIENT_SECRET=... \
  --from-literal=ACHERON_AIOSTREAMS__PASSWORD=...
helm install acheron oci://ghcr.io/aelytud/charts/acheron -n acheron -f values.yaml
```

```yaml
# values.yaml
config:
  server:
    public_url: https://acheron.example.com
  auth:
    roles: { admin: [grp-acheron-admin] }
    oidc:
      enabled: true
      issuer_url: https://auth.example.com/application/o/acheron/
      client_id: acheron
  aiostreams:
    url: http://aiostreams.aiostreams.svc
    uuid: 00000000-0000-0000-0000-000000000000
  library:
    folders:
      - { name: Movies, path: /media/movies }
      - { name: Series, path: /media/series }
library:
  mounts:
    - name: media
      mountPath: /media
      nfs: { server: nas.example.com, path: /data/media }
secrets:
  existingSecret: acheron-secrets
extraEnv:
  - name: ACHERON_DATABASE__URL
    valueFrom:
      secretKeyRef: { name: acheron-db-app, key: uri }
ingress:
  enabled: true
  className: traefik
  host: acheron.example.com
```

`config:` is written to `/etc/acheron/acheron.yaml` as it is. Routing: `/api/` to the server, `/` to
the web image, on the same host.

## Secrets

All variables are listed in [configuration.md](configuration.md#secrets-environment-only). Changing
`ACHERON_AUTH__SESSION__SECRET` signs everyone out. After changing a Secret that the chart did not
create, restart the server: `kubectl -n acheron rollout restart deploy/acheron-server`.

## Authentik

Generic setup (OIDC provider, proxy outpost):
[KronosUI/docs/platform/authentication.md](https://github.com/Aelytud/KronosUI/blob/main/docs/platform/authentication.md).

1. Groups: `grp-acheron-access` (watch) and `grp-acheron-admin` (everything).
2. Provider: OAuth2/OpenID, confidential, client id `acheron`, redirect URI
   `https://acheron.example.com/api/v1/auth/oidc/callback`, with a signing key. The groups must be in
   the claim `groups`.
3. Application with the slug `acheron`, bound to both groups, so nobody else can sign in.
4. Client secret in `ACHERON_AUTH__OIDC__CLIENT_SECRET`.

What a group may do can be changed in the app under Settings.

## AIOStreams

Acheron talks to an existing instance. In the same cluster use the address of its Service, e.g.
`http://aiostreams.aiostreams.svc`. How to get the UUID and the password:
[configuration.md](configuration.md#uuid-and-password).

The videos themselves are fetched by Acheron, not by the browser. The server therefore needs access
to the internet and, if AIOStreams passes streams through its own proxy or usenet engine, to the
public address of AIOStreams (its `BASE_URL`) from inside the cluster. If an IP allow list protects
that address, the pod network must be on it.

## Media

Each entry of `library.mounts` has a `name`, a `mountPath` and either `nfs` or `existingClaim`.
The mount paths have to match `config.library.folders`.

- **NFS** is mounted by the node, so the node needs access to the export. An export that only allows
  reading is enough. Namespaces with the Pod Security level `restricted` reject NFS volumes in a pod;
  use a PersistentVolume and `existingClaim` there.
- **Permissions**: the server runs as user and group 65532. Files need to be readable and folders
  searchable for others, or the export maps all users to one that may read (`all_squash`).
- **Existing claim**: a `ReadWriteOnce` claim that is used by another pod only works on the same node.
  Use `ReadOnlyMany` or `ReadWriteMany` for shared media.

A folder that is not mounted is reported as an error of the scan on the library page.

## Database

PostgreSQL, for example with CloudNativePG: the Secret `<cluster>-app` contains the address under
`uri`. Migrations run at startup. Without a database, history, watchlists and corrected matches are
lost on every restart.

## Resources

Passing on and repackaging needs little. Converting the picture uses as many cores as it gets and up
to 1 GiB of memory per stream; the memory limit has to fit `config.playback.max_transcodes`. The chart
sets no CPU limit, because a throttled conversion stutters.

The cache holds the segments of all running sessions. Films in 4K can take tens of GB each. When an
`emptyDir` grows beyond `cache.sizeLimit`, Kubernetes evicts the pod. Raise the limit or use
`cache.persistence` if many people watch at the same time.

## Ingress

Video is one long response, so the ingress must not buffer it or end it early. Traefik works without
annotations. For ingress-nginx:

```yaml
ingress:
  annotations:
    nginx.ingress.kubernetes.io/proxy-buffering: "off"
    nginx.ingress.kubernetes.io/proxy-read-timeout: "3600"
    nginx.ingress.kubernetes.io/proxy-send-timeout: "3600"
```

## Network policy

`networkPolicy.enabled: true` lets only the ingress and Prometheus in. Outgoing traffic is open except
for link-local and metadata addresses, because the hosts of the videos are not known in advance.
