import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import java.util.stream.Collectors;
import org.languagetool.AnalyzedTokenReadings;
import org.languagetool.JLanguageTool;
import org.languagetool.Languages;

/**
 * Prints the chunks LanguageTool assigns to the words of each line of the standard input, before disambiguation:
 * one line per line, words separated by U+001F, "\u001E" between sentences, each word as "word/chunk,chunk".
 *
 * Usage: java -cp (classpath of LanguageTool) ChunkExporter.java (language code)
 */
public class ChunkExporter {
    public static void main(String[] args) throws Exception {
        JLanguageTool languageTool = new JLanguageTool(Languages.getLanguageForShortCode(args[0]));
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream output = new PrintStream(System.out, false, "UTF-8");
        for (String line = reader.readLine(); line != null; line = reader.readLine()) {
            List<String> sentences = new ArrayList<>();
            for (String sentence : languageTool.sentenceTokenize(line)) {
                List<String> words = new ArrayList<>();
                for (AnalyzedTokenReadings word : languageTool.getRawAnalyzedSentence(sentence).getTokensWithoutWhitespace()) {
                    if (!word.getToken().isEmpty()) {
                        words.add(word.getToken() + "/" + word.getChunkTags().stream()
                            .map(chunk -> chunk.getChunkTag()).collect(Collectors.joining(",")));
                    }
                }
                sentences.add(String.join("\u001F", words));
            }
            output.print(String.join("\u001E", sentences) + "\n");
        }
        output.flush();
    }
}
