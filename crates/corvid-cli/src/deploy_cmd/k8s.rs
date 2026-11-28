//! corvid deploy k8s: Kubernetes manifests for the packaged app.

use super::*;

pub fn run_k8s(app: &Path, out: &Path) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let plan = DeploymentPlan::new(app_name);
    fs::create_dir_all(out)
        .with_context(|| format!("create k8s deploy dir `{}`", out.display()))?;
    fs::write(out.join("deployment.yaml"), render_k8s(plan)).context("write k8s deployment")?;
    println!("k8s manifest: {}", out.join("deployment.yaml").display());
    Ok(())
}

pub(super) fn render_k8s(plan: DeploymentPlan<'_>) -> String {
    let app_name = plan.app_name;
    let port = plan.port;
    let health_path = plan.health_path;
    let readiness_path = plan.readiness_path;
    format!(
        r#"apiVersion: v1
kind: ConfigMap
metadata:
  name: {app_name}-config
data:
  CORVID_APP_ENV: production
  CORVID_CONNECTOR_MODE: mock
  CORVID_TRACE_DIR: /data/traces
  CORVID_REQUIRE_APPROVALS: "true"
---
apiVersion: apps/v1
kind: Deployment
metadata:
  name: {app_name}
spec:
  replicas: 1
  selector:
    matchLabels:
      app: {app_name}
  template:
    metadata:
      labels:
        app: {app_name}
    spec:
      containers:
        - name: {app_name}
          image: corvid/{app_name}:local
          ports:
            - containerPort: {port}
          envFrom:
            - configMapRef:
                name: {app_name}-config
          readinessProbe:
            httpGet:
              path: {readiness_path}
              port: {port}
          livenessProbe:
            httpGet:
              path: {health_path}
              port: {port}
---
apiVersion: v1
kind: Service
metadata:
  name: {app_name}
spec:
  selector:
    app: {app_name}
  ports:
    - port: 80
      targetPort: {port}
"#
    )
}
