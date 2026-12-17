import { useState } from "react";

type Fields = { full_name: string; email: string; topic: string };
export function ContactForm({ source }: { source: Fields }) {
	const [fields, setFields] = useState<Fields>({
		full_name: "",
		email: "",
		topic: "",
	});
	const [applied, setApplied] = useState(false);
	const values: [keyof Fields, string][] = [
		["full_name", "Full name"],
		["email", "Email"],
		["topic", "Topic"],
	];
	return (
		<>
			<p>Review the extracted fields. Nothing is sent or saved.</p>
			{!applied && (
				<>
					<dl>
						{values.map(([key, label]) => (
							<div key={key}>
								<dt>{label}</dt>
								<dd>{source[key]}</dd>
							</div>
						))}
					</dl>
					<button
						className="primary"
						type="button"
						onClick={() => {
							setFields((current) => ({
								full_name: current.full_name || source.full_name,
								email: current.email || source.email,
								topic: current.topic || source.topic,
							}));
							setApplied(true);
						}}
					>
						Apply to local form
					</button>
				</>
			)}
			<fieldset>
				<legend>Local scratch form</legend>
				{values.map(([key, label]) => (
					<div key={key}>
						<label>
							{label}{" "}
							<input
								value={fields[key]}
								autoComplete="off"
								maxLength={96}
								onChange={(event) => {
									const value = event.currentTarget.value;
									setFields((current) => ({ ...current, [key]: value }));
								}}
							/>
						</label>
					</div>
				))}
			</fieldset>
			{applied && (
				<>
					<p>
						<strong>Unsent email draft preview</strong>
					</p>
					<p>
						To: {fields.email}
						<br />
						Subject: Re: {fields.topic}
					</p>
					<p>
						Hi {fields.full_name}, thanks for reaching out about {fields.topic}.
						I’ve received your message and will follow up.
					</p>
				</>
			)}
		</>
	);
}
