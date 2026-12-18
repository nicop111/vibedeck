import DOMPurify from "dompurify";
import { marked } from "marked";

/** Markdown to HTML without links, images, forms or styles: the text may come from any repository. */
export function render(md: string): string {
  return DOMPurify.sanitize(marked.parse(md, { async: false, gfm: true }), {
    USE_PROFILES: { html: true },
    FORBID_TAGS: [
      "style",
      "form",
      "input",
      "button",
      "textarea",
      "select",
      "img",
      "picture",
      "video",
      "audio",
      "iframe",
    ],
    FORBID_ATTR: ["href", "src", "srcset", "style", "id", "name", "class", "action"],
  });
}
