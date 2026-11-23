module.exports = {
  forbidden: [
    {
      name: "apps-keep-to-themselves",
      comment: "An app never imports the code of another app.",
      severity: "error",
      from: { path: "^apps/([^/]+)/" },
      to: { path: "^apps/", pathNot: "^apps/$1/" },
    },
  ],
  options: { doNotFollow: { path: "node_modules" } },
};
