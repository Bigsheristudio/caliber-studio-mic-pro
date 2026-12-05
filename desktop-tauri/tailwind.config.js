/** @type {import('tailwindcss').Config} */
export default {
  content: ["./index.html", "./src/**/*.{js,ts,jsx,tsx}"],
  theme: {
    extend: {
      colors: {
        obsidian: "#0A0D10",
        panel: "#11161C",
        hairline: "#1F2833",
        champagne: "#D8B978",
        emerald: "#10B981",
        amber: "#F59E0B",
        crimson: "#EF4444",
      },
    },
  },
  plugins: [],
};
