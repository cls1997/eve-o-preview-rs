import { createRoot } from "react-dom/client";
import "./style.css";
const overlay = location.search.includes("overlay");
const App = (
	await (location.search.includes("dashboard")
		? import("./Dashboard")
		: overlay
			? import("./Overlay")
			: import("./App"))
).default;
const root = document.getElementById("root");
if (root) createRoot(root).render(<App />);
