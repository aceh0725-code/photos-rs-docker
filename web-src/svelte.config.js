// The old screens were JSX, which drops whitespace between tags and around line
// breaks. Do the same for our templates so inline elements keep the old spacing.
function jsxWhitespace() {
  return {
    name: "jsx-whitespace",
    markup({ content }) {
      const parts = content.split(/(<script[\s\S]*?<\/script>|<style[\s\S]*?<\/style>)/);
      const code = parts
        .map((p, i) => (i % 2 ? p : p.replace(/([>}])\s*\n\s*([<{])/g, "$1$2").replace(/>\s*\n\s*/g, ">").replace(/\s*\n\s*</g, "<")))
        .join("");
      return { code };
    },
  };
}
export default { compilerOptions: { runes: true }, preprocess: [jsxWhitespace()] };
