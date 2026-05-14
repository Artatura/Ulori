import type { Metadata } from "next";
import "./styles.css";

export const metadata: Metadata = {
  title: "Ulori",
  description:
    "An Artatura Labs experimental Rust-first Linux userspace for local, privacy-first, agentic computing.",
  metadataBase: new URL("https://ulori.artatura.com"),
  icons: {
    icon: [
      { url: "/favicon.svg", type: "image/svg+xml" },
      { url: "/favicon-32.png", sizes: "32x32", type: "image/png" }
    ],
    apple: [{ url: "/icon-1024.png", sizes: "1024x1024", type: "image/png" }]
  },
  openGraph: {
    title: "Ulori",
    description:
      "A Rust-first Linux userspace for local, privacy-first, agentic computing.",
    url: "https://ulori.artatura.com",
    siteName: "Ulori",
    type: "website"
  }
};

export default function RootLayout({
  children
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  );
}
