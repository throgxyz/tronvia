fn main() -> Result<(), Box<dyn std::error::Error>> {
    let spec_path = "openapi/trongrid.yaml";
    println!("cargo:rerun-if-changed={spec_path}");

    let spec = std::fs::read_to_string(spec_path)?;
    let spec: openapiv3::OpenAPI = serde_yaml::from_str(&spec)?;
    let mut generator = progenitor::Generator::default();
    let tokens = generator.generate_tokens(&spec)?;
    let ast = syn::parse2(tokens)?;
    let content = prettyplease::unparse(&ast);

    let out = std::path::Path::new(&std::env::var("OUT_DIR")?).join("trongrid.rs");
    std::fs::write(out, content)?;
    Ok(())
}
