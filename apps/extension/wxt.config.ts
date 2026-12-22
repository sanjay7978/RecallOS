import { defineConfig } from "wxt";

export default defineConfig({
  manifest: {
    name: "RecallOS History Exporter",
    description: "Review and export approved Chrome visits for local import in RecallOS.",
    minimum_chrome_version: "115",
    incognito: "not_allowed",
    permissions: ["storage"],
    optional_permissions: ["history"],
    action: { default_title: "Open RecallOS History Exporter" },
    content_security_policy: {
      extension_pages: "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'",
    },
  },
});
