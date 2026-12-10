// The values `search_jobs` accepts (from its tool definition), with names for the UI.

export type Option = { value: string; label: string };

const NAMES: Record<string, string> = {
  on_site: "On-site",
  "laravel-php": "Laravel",
  "laravel-rust": "Laravel (Rust)",
  "laravel-go": "Laravel (Go)",
  "vue-js": "Vue.js",
  "next-js": "Next.js",
  "inertia-js": "Inertia.js",
  alpinejs: "Alpine.js",
  nodejs: "Node.js",
  nestjs: "NestJS",
  "c-sharp": "C#",
  cplusplus: "C++",
  "dot-net": ".NET",
  "ai-llm": "AI / LLM",
  "ai-agents": "AI agents",
  "ci-cd": "CI/CD",
  api: "API",
  devops: "DevOps",
  saas: "SaaS",
  "e-commerce": "E-commerce",
  "amazon-web-services": "AWS",
  "google-cloud-platform": "Google Cloud",
  "microsoft-azure": "Azure",
  "microsoft-sql-server": "SQL Server",
  "github-actions": "GitHub Actions",
  "github-copilot": "GitHub Copilot",
  "claude-by-anthropic": "Claude",
  "claude-code": "Claude Code",
  chatgpt: "ChatGPT",
  openai: "OpenAI",
  php: "PHP",
  mysql: "MySQL",
  postgresql: "PostgreSQL",
  mariadb: "MariaDB",
  mongodb: "MongoDB",
  graphql: "GraphQL",
  javascript: "JavaScript",
  typescript: "TypeScript",
  golang: "Go",
  ios: "iOS",
  swiftui: "SwiftUI",
  nativephp: "NativePHP",
  livewire: "Livewire",
  c_level: "C-level",
  mid_level: "Mid-level",
  full_time: "Full-time",
  part_time: "Part-time",
  co_founder: "Co-founder",
};

/** "mid_level" -> "Mid-level", "react-native" -> "React native". */
export function label(value: string): string {
  const known = NAMES[value];
  if (known) return known;
  const words = value.replace(/[-_]/g, " ");
  return words.charAt(0).toUpperCase() + words.slice(1);
}

const options = (values: string[]): Option[] => values.map((value) => ({ value, label: label(value) }));

export const WORKPLACE = options(["remote", "hybrid", "on_site"]);

export const EMPLOYMENT = options([
  "full_time",
  "part_time",
  "contract",
  "freelance",
  "temporary",
  "internship",
  "co_founder",
  "apprenticeship",
  "seasonal",
  "volunteer",
  "other",
]);

export const SENIORITY = options(["junior", "mid_level", "senior", "staff", "c_level"]);

export const INTENTS = options([
  "fullstack",
  "backend",
  "frontend",
  "api",
  "saas",
  "e-commerce",
  "fintech",
  "healthtech",
  "ai-llm",
  "ai-agents",
  "vector-search",
  "devops",
  "ci-cd",
  "testing",
  "mobile",
  "integrations",
  "project-management",
  "forward-deployed-engineer",
]);

export const SKILLS = options([
  "laravel-php", "laravel-rust", "laravel-go", "livewire", "inertia-js", "filament", "alpinejs", "statamic", "laravel-nova", "laravel-cloud",
  "laravel-forge", "laravel-vapor", "envoyer", "pest", "nativephp", "vue-js", "react", "next-js", "nuxt",
  "angularjs", "tailwind", "bootstrap", "jquery", "vite", "react-native", "expo", "flutter", "ionic",
  "capacitor", "ios", "android", "swiftui", "php", "javascript", "typescript", "python", "java", "golang",
  "c-sharp", "ruby", "kotlin", "swift", "dart", "cplusplus", "rust", "symfony", "codeigniter", "cakephp",
  "yii", "wordpress", "woocommerce", "magento", "drupal", "phpunit", "composer", "nodejs", "nestjs", "django",
  "flask", "fastapi", "rails", "spring", "dot-net", "mysql", "postgresql", "mariadb", "redis", "mongodb",
  "elasticsearch", "microsoft-sql-server", "oracle", "firebase", "kafka", "rabbitmq", "graphql",
  "amazon-web-services", "google-cloud-platform", "microsoft-azure", "digitalocean", "cloudflare", "docker",
  "kubernetes", "terraform", "nginx", "github", "gitlab", "bitbucket", "github-actions", "jenkins", "datadog",
  "sentry", "playwright", "cypress", "jest", "vitest", "selenium", "claude-by-anthropic", "claude-code",
  "cursor", "github-copilot", "chatgpt", "openai", "codex", "gemini", "stripe", "oauth", "shopify", "figma",
  "jira",
]);

/** Steps the salary filter accepts (annual USD). */
export const SALARY_STEPS = [80_000, 100_000, 120_000, 150_000];

export const STATUSES: Option[] = [
  { value: "new", label: "New" },
  { value: "seen", label: "Seen" },
  { value: "saved", label: "Saved" },
  { value: "applied", label: "Applied" },
  { value: "interview", label: "Interview" },
  { value: "offer", label: "Offer" },
  { value: "rejected", label: "Rejected" },
  { value: "hidden", label: "Hidden" },
];
