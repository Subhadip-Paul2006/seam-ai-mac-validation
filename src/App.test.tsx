// @vitest-environment jsdom
import {
	act,
	cleanup,
	fireEvent,
	render,
	screen,
	waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { App } from "./App";

const { calls, events } = vi.hoisted(() => ({
	calls: vi.fn(),
	events: new Map<string, (event: { payload: unknown }) => void>(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: calls }));
vi.mock("@tauri-apps/api/event", () => ({
	listen: async (
		name: string,
		receive: (event: { payload: unknown }) => void,
	) => {
		events.set(name, receive);
		return () => events.delete(name);
	},
}));
const config = {
	shortcut: "Ctrl+Shift+J",
	shortcuts: ["Ctrl+Shift+J", "Ctrl+Shift+K", "Ctrl+Shift+L"],
	scope: "Focused window",
	portal: false,
	readiness: "ready",
	load_ms: 60,
};
const send = (name: string, payload: unknown) =>
	events.get(name)?.({ payload });
const terminal = {
	kind: "terminal",
	command: "git status",
	explanation: "Review before copying.",
};
function result(id: number, task: unknown) {
	act(() => {
		send("waiting", [id, false]);
		send("review", [id, { task, score: 92, evidence: "Test evidence" }]);
	});
}
beforeEach(async () => {
	calls.mockReset().mockImplementation(async (name) => {
		switch (name) {
			case "settings":
				return config;
			case "presented":
				return {
					capture: 10,
					ocr: 51,
					routing: 3,
					action: 2,
					render: 18,
					total: 84,
				};
			case "confirm":
				return [250, 350];
			default:
				return undefined;
		}
	});
	render(<App />);
	await screen.findByText("Local reader");
});
afterEach(() => {
	cleanup();
	events.clear();
});
describe("Review panel", () => {
	it("minimizes without requesting a capture", () => {
		fireEvent.click(screen.getByRole("button", { name: "Minimize" }));
		expect(calls).toHaveBeenCalledWith("keep_in_background");
		expect(calls).not.toHaveBeenCalledWith("manual");
	});

	it("distinguishes Windows OCR runtime failure from a bad model", () => {
		act(() =>
			send("settings-updated", {
				...config,
				readiness: "failed",
				reader_problem: "windows_runtime",
			}),
		);
		expect(screen.getByText(/beside Seam.exe/)).toBeTruthy();
		act(() =>
			send("settings-updated", {
				...config,
				readiness: "failed",
				reader_problem: "model_corrupt",
			}),
		);
		expect(screen.getByText(/failed verification/)).toBeTruthy();
		act(() =>
			send("settings-updated", {
				...config,
				readiness: "failed",
				reader_problem: "<private path>",
			}),
		);
		expect(screen.getByText(/packaged English model/)).toBeTruthy();
		expect(screen.queryByText(/private path/)).toBeNull();
	});

	it("uses an immediate shortcut instead of a desktop capture countdown", () => {
		const shortcut = screen.getByRole("combobox", {
			name: "Shortcut",
		}) as HTMLSelectElement;
		expect(shortcut.value).toBe("Ctrl+Shift+J");
		expect(Array.from(shortcut.options, (option) => option.value)).toEqual(
			config.shortcuts,
		);
		expect(screen.queryByRole("button", { name: "Capture in 3s" })).toBeNull();
		expect(screen.queryByRole("button", { name: "Choose source." })).toBeNull();
		expect(calls).not.toHaveBeenCalledWith("manual");
	});

	it("keeps the authorized Wayland source picker", () => {
		act(() => send("settings-updated", { ...config, portal: true }));
		fireEvent.click(screen.getByRole("button", { name: "Choose source." }));
		expect(calls).toHaveBeenCalledWith("manual");
	});

	it("renders only known macOS capture stages and keeps existing generic faults", () => {
		act(() => {
			send("waiting", [1, false]);
			send("fault", [1, { mac_unavailable: "window_changed" }]);
		});
		expect(screen.getByText(/mac-window-changed/)).toBeTruthy();
		expect(screen.queryByRole("button", { name: "Copy…" })).toBeNull();
		act(() => {
			send("waiting", [2, true]);
			send("fault", [2, { mac_unavailable: "<untrusted window title>" }]);
		});
		expect(screen.getByText(/The window could not be read/)).toBeTruthy();
		expect(screen.queryByText(/untrusted window title/)).toBeNull();
		act(() => {
			send("waiting", [3, false]);
			send("fault", [3, "unavailable"]);
		});
		expect(screen.getByText(/That window is not available/)).toBeTruthy();
	});

	it("requires deliberate action after render, not the trigger key", async () => {
		result(1, terminal);
		const button = screen.getByRole("button", {
			name: "Copy…",
		}) as HTMLButtonElement;
		expect(button.disabled).toBe(true);
		fireEvent.keyDown(window, { key: " " });
		await waitFor(() => expect(button.disabled).toBe(false));
		expect(calls.mock.calls.some(([name]) => name === "confirm")).toBe(false);
		fireEvent.click(button);
		await screen.findByText(/Copied/);
		expect(calls).toHaveBeenCalledWith("confirm", {
			id: 1,
			revision: 0,
			save: false,
		});
	});
	it("measures same-kind replacement, ignores stale output and clears on Escape", async () => {
		result(4, terminal);
		await screen.findByText("84 ms");
		result(5, { ...terminal, command: "git branch" });
		await waitFor(() =>
			expect(calls).toHaveBeenCalledWith("presented", { id: 5 }),
		);
		act(() => send("review", [4, { task: terminal }]));
		expect(screen.getByText("git branch")).toBeTruthy();
		fireEvent.keyDown(window, { key: "Escape" });
		expect(screen.queryByText("git branch")).toBeNull();
		expect(calls).toHaveBeenCalledWith("dismiss", { id: 5 });
		act(() => send("review", [5, { task: terminal }]));
		expect(screen.queryByText("git status")).toBeNull();
	});
	it("treats markup as text and asks only for the edited reply", async () => {
		result(8, { kind: "reply", draft: "<img src=x onerror=alert(1)>" });
		expect(document.querySelector("img")).toBeNull();
		fireEvent.change(screen.getByRole("textbox"), {
			target: { value: "Thank you" },
		});
		await screen.findByText("84 ms");
		fireEvent.click(screen.getByText("Copy…"));
		await screen.findByText(/Copied/);
		expect(calls).toHaveBeenCalledWith("confirm", {
			id: 8,
			revision: 1,
			save: false,
		});
	});
	it("updates a blank cell before requesting a destination", async () => {
		result(2, {
			kind: "table",
			cells: [
				["Item", "Count"],
				["Pens", ""],
			],
			warning: true,
		});
		fireEvent.change(screen.getByLabelText("Row 2, column 2"), {
			target: { value: "31" },
		});
		await screen.findByText("84 ms");
		fireEvent.click(screen.getByText("Save TSV…"));
		await screen.findByText(/Saved/);
		expect(calls).toHaveBeenCalledWith("confirm", {
			id: 2,
			revision: 1,
			save: true,
		});
	});
	it("offers retry, never a write, for a denied or uncertain result", () => {
		act(() => {
			send("waiting", [1, false]);
			send("fault", [1, "denied"]);
		});
		expect(screen.getByText(/Capture was denied/)).toBeTruthy();
		result(2, { kind: "unknown", reason: "No request" });
		expect(screen.queryByText("Copy…")).toBeNull();
		expect(screen.getByText("No request")).toBeTruthy();
	});
});

it("lets the user retry an unmatched portal capture without exporting it", () => {
	act(() => send("settings-updated", { ...config, portal: true }));
	result(1, { kind: "unknown", reason: "Zoom in on the text." });
	expect(screen.getByText("Zoom in on the text.")).toBeTruthy();
	expect(screen.queryByRole("button", { name: /Copy/ })).toBeNull();
	fireEvent.click(
		screen.getByRole("button", { name: "Choose another source" }),
	);
	expect(calls).toHaveBeenCalledWith("manual");
});

it("reveals unmatched text only on request and submits edits before confirmation", async () => {
	act(() => {
		send("waiting", [1, false]);
		send("review", [
			1,
			{
				task: { kind: "unknown", reason: "Try one window." },
				score: 0,
				evidence: "Text detected",
			},
			true,
		]);
	});
	await screen.findByText("84 ms");
	expect(screen.queryByRole("textbox")).toBeNull();
	expect(calls).not.toHaveBeenCalledWith("reveal_text", { id: 1 });
	calls.mockResolvedValueOnce({
		task: { kind: "text", content: "First line", truncated: true },
		score: 0,
		evidence: "Local OCR",
	});
	fireEvent.click(screen.getByRole("button", { name: "Review detected text" }));
	const box = await screen.findByRole("textbox");
	expect(screen.getByText(/Partial text/)).toBeTruthy();
	expect(calls).toHaveBeenCalledWith("reveal_text", { id: 1 });
	fireEvent.change(box, { target: { value: "Edited" } });
	await waitFor(() =>
		expect((screen.getByText("Copy…") as HTMLButtonElement).disabled).toBe(
			false,
		),
	);
	expect(calls).toHaveBeenCalledWith("revise", {
		id: 1,
		revision: 1,
		edit: { kind: "text", content: "Edited" },
	});
	fireEvent.click(screen.getByText("Copy…"));
	await screen.findByText(/Copied/);
	expect(calls).toHaveBeenCalledWith("confirm", {
		id: 1,
		revision: 1,
		save: false,
	});
});

// Contact capture requires explicit apply; the scratch view never invokes external writes.
it("applies contact data only on approval and resets on the next capture", async () => {
	const form = {
		kind: "contact_form",
		full_name: "Alex Demo",
		email: "alex@example.com",
		topic: "Account Support",
	};
	result(1, form);
	await screen.findByRole("heading", { name: "Contact form review" });
	const name = screen.getByRole<HTMLInputElement>("textbox", {
		name: "Full name",
	});
	expect(name.value).toBe("");
	expect(screen.queryByText("Unsent email draft preview")).toBeNull();
	fireEvent.change(name, { target: { value: "Existing Name" } });
	fireEvent.click(screen.getByRole("button", { name: "Apply to local form" }));
	expect(name.value).toBe("Existing Name");
	expect(
		screen.getByRole<HTMLInputElement>("textbox", { name: "Email" }).value,
	).toBe("alex@example.com");
	expect(screen.getByText("Unsent email draft preview")).toBeTruthy();
	expect(
		calls.mock.calls.some(([event]) =>
			["confirm", "revise", "send"].includes(event),
		),
	).toBe(false);
	result(2, form);
	expect(
		screen.getByRole<HTMLInputElement>("textbox", { name: "Full name" }).value,
	).toBe("");
	expect(screen.queryByText("Unsent email draft preview")).toBeNull();
});
