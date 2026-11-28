//! corvid deploy k8s: Kubernetes manifests for the packaged app.

use super::*;

pub fn run_k8s(app: &Path, out: &Path, connector_mode: Option<corvid_ast::ConnectorMode>) -> Result<()> {
    let app_name = app
        .file_name()
        .and_then(|name| name.to_str())
        .context("app path must end in a valid directory name")?;
    let needs = DeployNeeds::for_app(app, connector_mode)?;
    let plan = DeploymentPlan::new(app_name, &needs);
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
    let mode_args: String = plan.needs.serve_mode_args().iter().map(|arg| format!(", \"{arg}\"")).collect();
    // Each variable the program reads comes from the `<app>-secrets`
    // Secret the operator creates; no value is written here.
    let env: String = if plan.needs.variables.is_empty() {
        String::new()
    } else {
        let mut env = String::from("          env:\n");
        for v in &plan.needs.variables {
            env.push_str(&format!(
                "            - name: {name}\n              valueFrom:\n                secretKeyRef:\n                  name: {app_name}-secrets\n                  key: {name}\n",
                name = v.name
            ));
        }
        env
    };
    let container_entrypoint = plan.container_entrypoint;
    format!(
        r#"apiVersion: apps/v1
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
          args: ["serve", "{container_entrypoint}", "--listen", "0.0.0.0:{port}"{mode_args}]
          ports:
            - containerPort: {port}
{env}          readinessProbe:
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
