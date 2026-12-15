/** @type {import('next').NextConfig} */
const nextConfig = {
  images: {
    remotePatterns: [],
    formats: ['image/avif', 'image/webp'],
  },
  experimental: {
    // Keep imports granular for frequently used libraries.
    optimizePackageImports: ['@tanstack/react-query', 'zustand', 'lucide-react'],
  },
};

export default nextConfig;
