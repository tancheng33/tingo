using System.Diagnostics;
using System.Text.Json;
using HuiYi.Speech;

if (args.Length is not (1 or 3))
    throw new ArgumentException("Usage: Probe MODEL_DIR [sample.wav result.json]");

var store = new ModelStore(Path.GetFullPath(args[0]));
if (args.Length == 1)
{
    await store.Download(AsrModel.SenseVoice, null, CancellationToken.None);
    return;
}
if (!store.IsReady(AsrModel.SenseVoice))
    throw new InvalidOperationException("Missing local HuiYi models.");

var watch = Stopwatch.StartNew();
using var recognizer = new Recognizer(store, threads: 4, model: AsrModel.SenseVoice, language: "auto");
Console.Error.WriteLine($"Recognizer setup {watch.Elapsed.TotalSeconds:F2}s");
watch.Restart();
var session = await MacMediaImport.Recognize(
    Path.GetFullPath(args[1]), recognizer, store, true, null, CancellationToken.None);
Console.Error.WriteLine($"File import {watch.Elapsed.TotalSeconds:F2}s");
var sentences = session.Lines.Select(line => new
{
    speaker = line.Voice,
    start_ms = (long)Math.Round(line.T * 1000),
    end_ms = (long)Math.Round((line.End ?? throw new InvalidDataException()) * 1000),
    text = line.Src
});
File.WriteAllText(args[2], JsonSerializer.Serialize(new { sentences }));
