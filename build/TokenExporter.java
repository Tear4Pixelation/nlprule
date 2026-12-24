import java.io.BufferedReader;
import java.io.InputStreamReader;
import java.io.PrintStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.List;
import org.languagetool.JLanguageTool;
import org.languagetool.Language;
import org.languagetool.Languages;

/**
 * Splits each line of the standard input into sentences and words like LanguageTool. Prints one line per line with
 * the words, without whitespace, separated by U+001F, and "\u001E" between sentences.
 *
 * Usage: java -cp (classpath of LanguageTool) TokenExporter.java (language code)
 */
public class TokenExporter {
    public static void main(String[] args) throws Exception {
        Language language = Languages.getLanguageForShortCode(args[0]);
        JLanguageTool languageTool = new JLanguageTool(language);
        BufferedReader reader = new BufferedReader(new InputStreamReader(System.in, StandardCharsets.UTF_8));
        PrintStream output = new PrintStream(System.out, false, "UTF-8");
        for (String line = reader.readLine(); line != null; line = reader.readLine()) {
            List<String> sentences = new ArrayList<>();
            for (String sentence : languageTool.sentenceTokenize(line)) {
                List<String> words = new ArrayList<>();
                for (String word : language.getWordTokenizer().tokenize(sentence)) {
                    if (!word.trim().isEmpty() && !word.equals("\u200B") && !word.equals("\u00A0")) {
                        words.add(word);
                    }
                }
                sentences.add(String.join("\u001F", words));
            }
            output.print(String.join("\u001E", sentences) + "\n");
        }
        output.flush();
    }
}
